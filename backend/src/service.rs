use crate::{
    detector::{
        compatible_loaders, detect_server_environment, is_proxy_platform,
        list_dir_names,
    },
    jar_parser::parse_jar_metadata,
    models::{
        HistoryEntryDto, InstalledPluginDto, JarPluginMeta, PluginSource, ServerDetectionDto,
    },
    providers::{get_project_versions, identify_by_hashes, pick_best_compatible_version},
    security::{
        build_http_client, download_verified_jar, http_err, normalize_plugin_key,
        sanitize_plugin_filename, validate_existing_filename,
    },
    settings::ExtensionSettingsData,
};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use shared::{State, models::server::Server};
use futures_util::StreamExt;
use sqlx::Row;
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    str::FromStr,
    sync::{Arc, LazyLock, Mutex},
};
use uuid::Uuid;

pub async fn load_settings(state: &State) -> Result<ExtensionSettingsData, anyhow::Error> {
    let settings = state.settings.get().await?;
    Ok(settings
        .find_extension_settings::<ExtensionSettingsData>()
        .cloned()
        .unwrap_or_default())
}

pub async fn get_server_config_dto(
    state: &State,
    server: &Server,
    force_redetect: bool,
) -> Result<ServerDetectionDto, anyhow::Error> {
    let row = sqlx::query(
        r#"
        SELECT detected_platform, detected_mc_version, detected_at,
               override_platform, override_mc_version,
               dirty_since_restart, last_update_check_at
        FROM dev_adi_plugin_installer_server_config
        WHERE server_uuid = $1
        "#,
    )
    .bind(server.uuid)
    .fetch_optional(state.database.read())
    .await?;

    let (
        mut detected_platform,
        mut detected_mc_version,
        mut detected_at,
        override_platform,
        override_mc_version,
        dirty_since_restart,
        last_update_check_at,
    ): (
        Option<String>,
        Option<String>,
        Option<DateTime<Utc>>,
        Option<String>,
        Option<String>,
        bool,
        Option<DateTime<Utc>>,
    ) = match row {
        Some(r) => (
            r.try_get("detected_platform").ok().flatten(),
            r.try_get("detected_mc_version").ok().flatten(),
            r.try_get("detected_at").ok().flatten(),
            r.try_get("override_platform").ok().flatten(),
            r.try_get("override_mc_version").ok().flatten(),
            r.try_get("dirty_since_restart").unwrap_or(false),
            r.try_get("last_update_check_at").ok().flatten(),
        ),
        None => (None, None, None, None, None, false, None),
    };

    let needs_detect = force_redetect
        || detected_at.is_none()
        || detected_at.is_some_and(|dt| Utc::now().signed_duration_since(dt).num_minutes() > 30);

    if needs_detect {
        if let Ok(outcome) = detect_server_environment(&state.database, server).await {
            detected_platform = outcome.platform;
            detected_mc_version = outcome.mc_version;
            detected_at = Some(Utc::now());

            let _ = sqlx::query(
                r#"
                INSERT INTO dev_adi_plugin_installer_server_config
                    (server_uuid, detected_platform, detected_mc_version, detected_at, updated_at)
                VALUES ($1, $2, $3, $4, now())
                ON CONFLICT (server_uuid) DO UPDATE SET
                    detected_platform = EXCLUDED.detected_platform,
                    detected_mc_version = EXCLUDED.detected_mc_version,
                    detected_at = EXCLUDED.detected_at,
                    updated_at = now()
                "#,
            )
            .bind(server.uuid)
            .bind(&detected_platform)
            .bind(&detected_mc_version)
            .bind(detected_at)
            .execute(state.database.write())
            .await;
        }
    }

    let effective_platform = override_platform
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| detected_platform.clone());
    let effective_mc_version = override_mc_version
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| detected_mc_version.clone());

    let compat = compatible_loaders(effective_platform.as_deref());
    let is_proxy = is_proxy_platform(effective_platform.as_deref());
    let target_dir = "/plugins".to_string();

    Ok(ServerDetectionDto {
        detected_platform,
        detected_mc_version,
        detected_at,
        override_platform,
        override_mc_version,
        effective_platform,
        effective_mc_version,
        compatible_loaders: compat,
        target_dir,
        is_proxy,
        dirty_since_restart,
        last_update_check_at,
    })
}

pub async fn mark_dirty(state: &State, server_uuid: Uuid, dirty: bool) {
    let _ = sqlx::query(
        r#"
        INSERT INTO dev_adi_plugin_installer_server_config (server_uuid, dirty_since_restart, updated_at)
        VALUES ($1, $2, now())
        ON CONFLICT (server_uuid) DO UPDATE SET
            dirty_since_restart = EXCLUDED.dirty_since_restart,
            updated_at = now()
        "#,
    )
    .bind(server_uuid)
    .bind(dirty)
    .execute(state.database.write())
    .await;
}

pub async fn ensure_target_dir(
    client: &wings_api::client::WingsClient,
    server_uuid: Uuid,
    target_dir: &str,
) -> Result<(), anyhow::Error> {
    let dir_name = target_dir.trim_start_matches('/');
    let _ = client
        .post_servers_server_files_create_directory(
            server_uuid,
            &wings_api::servers_server_files_create_directory::post::RequestBody {
                root: "/".into(),
                name: dir_name.into(),
            },
        )
        .await;
    Ok(())
}

async fn rename_file(
    client: &wings_api::client::WingsClient,
    server_uuid: Uuid,
    root: &str,
    from: &str,
    to: &str,
) -> Result<(), anyhow::Error> {
    let res = client
        .put_servers_server_files_rename_with(
            server_uuid,
            &wings_api::servers_server_files_rename::put::RequestBody {
                root: root.into(),
                files: vec![wings_api::servers_server_files_rename::put::RequestBodyFiles {
                    from: from.into(),
                    to: to.into(),
                }],
            },
            &wings_api::servers_server_files_rename::put::Extra {
                create_directories: true,
                ..Default::default()
            },
        )
        .await?;
    if res.renamed != 1 {
        return Err(http_err(
            StatusCode::BAD_GATEWAY,
            format!("Wings did not rename {from}."),
        ));
    }
    Ok(())
}

/// Best effort cleanup.
async fn delete_file(
    client: &wings_api::client::WingsClient,
    server_uuid: Uuid,
    root: &str,
    name: &str,
) {
    if let Err(err) = client
        .post_servers_server_files_delete(
            server_uuid,
            &wings_api::servers_server_files_delete::post::RequestBody {
                root: root.into(),
                files: vec![name.into()],
            },
        )
        .await
    {
        tracing::warn!(server = %server_uuid, file = %name, error = ?err, "plugin cleanup delete failed");
    }
}

/// Serializes file operations per server (within this panel instance).
pub async fn lock_server(server_uuid: Uuid) -> tokio::sync::OwnedMutexGuard<()> {
    static LOCKS: LazyLock<Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Default::default);
    let lock = LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(server_uuid)
        .or_default()
        .clone();
    lock.lock_owned().await
}

/// Enforces the subuser ignored-files list, which wings does not check on rename/delete.
pub fn ensure_not_ignored(
    server: &Server,
    root: &str,
    name: &str,
    subtree: bool,
) -> Result<(), anyhow::Error> {
    let mut server = server.clone();
    let path = std::path::Path::new(root).join(name);
    let ignored = if subtree {
        server.is_ignored_subtree(&path)
    } else {
        server.is_ignored(&path, false)
    };
    if ignored {
        return Err(http_err(
            StatusCode::FORBIDDEN,
            format!("You do not have access to {name}."),
        ));
    }
    Ok(())
}

async fn existing_names(
    client: &wings_api::client::WingsClient,
    server: &Server,
    dir: &str,
) -> Result<HashSet<String>, anyhow::Error> {
    Ok(list_dir_names(client, server, dir)
        .await?
        .into_iter()
        .map(|e| e.name.to_string())
        .collect())
}

/// Renames a plugin to or from `.disabled`. Returns the new name, or None if unchanged.
pub async fn set_plugin_enabled(
    state: &State,
    server: &Server,
    client: &wings_api::client::WingsClient,
    target_dir: &str,
    filename: &str,
    enabled: bool,
) -> Result<Option<String>, anyhow::Error> {
    let disabled = filename.to_ascii_lowercase().ends_with(".disabled");
    if enabled != disabled {
        return Ok(None);
    }
    let new_name = if enabled {
        filename[..filename.len() - ".disabled".len()].to_string()
    } else {
        format!("{filename}.disabled")
    };
    ensure_not_ignored(server, target_dir, filename, false)?;
    ensure_not_ignored(server, target_dir, &new_name, false)?;
    if existing_names(client, server, target_dir)
        .await?
        .contains(&new_name)
    {
        return Err(http_err(
            StatusCode::CONFLICT,
            format!("{new_name} already exists."),
        ));
    }
    rename_file(client, server.uuid, target_dir, filename, &new_name).await?;

    // drop any stale row that already uses the new name
    let _ = sqlx::query(
        "DELETE FROM dev_adi_plugin_installer_installed WHERE server_uuid = $1 AND filename = $2",
    )
    .bind(server.uuid)
    .bind(&new_name)
    .execute(state.database.write())
    .await;
    sqlx::query(
        "UPDATE dev_adi_plugin_installer_installed SET filename = $3, enabled = $4, updated_at = now() WHERE server_uuid = $1 AND filename = $2",
    )
    .bind(server.uuid)
    .bind(filename)
    .bind(&new_name)
    .bind(enabled)
    .execute(state.database.write())
    .await?;

    Ok(Some(new_name))
}

/// Restores a `.pi-backups` file, keeping the replaced JAR as a new backup so it can be undone.
pub async fn restore_backup(
    server: &Server,
    client: &wings_api::client::WingsClient,
    target_dir: &str,
    backup: &str,
    current: &str,
    target: &str,
) -> Result<String, anyhow::Error> {
    let _guard = lock_server(server.uuid).await;
    ensure_not_ignored(server, target_dir, current, false)?;
    ensure_not_ignored(server, target_dir, target, false)?;

    let backups = existing_names(client, server, &format!("{target_dir}/.pi-backups")).await?;
    if !backups.contains(backup) {
        return Err(http_err(StatusCode::NOT_FOUND, "Backup file no longer exists."));
    }
    let files = existing_names(client, server, target_dir).await?;
    if !files.contains(current) {
        return Err(http_err(
            StatusCode::CONFLICT,
            "This history entry is outdated: the plugin it replaced is no longer installed.",
        ));
    }
    if target != current && files.contains(target) {
        return Err(http_err(StatusCode::CONFLICT, format!("{target} already exists.")));
    }

    let undo = format!("{current}.{}.bak", Utc::now().timestamp_millis());
    let undo_path = format!(".pi-backups/{undo}");
    rename_file(client, server.uuid, target_dir, current, &undo_path).await?;

    let from = format!(".pi-backups/{backup}");
    if let Err(e) = rename_file(client, server.uuid, target_dir, &from, target).await {
        if let Err(restore) =
            rename_file(client, server.uuid, target_dir, &undo_path, current).await
        {
            tracing::error!(server = %server.uuid, backup = %undo, error = %restore, "failed to restore plugin after rollback error");
        }
        return Err(e);
    }
    Ok(undo)
}

pub struct InstallRequest {
    pub source: PluginSource,
    pub project_id: Option<String>,
    pub project_slug: Option<String>,
    pub project_name: String,
    pub project_url: Option<String>,
    pub icon_url: Option<String>,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub download_url: String,
    pub filename: String,
    pub replace_filename: Option<String>,
    pub action: &'static str,
    pub actor_uuid: Uuid,
    pub allow_any_https: bool,
}

pub struct InstallResult {
    pub filename: String,
    pub plugin_meta: JarPluginMeta,
    pub sha256: String,
    pub replaced_filename: Option<String>,
    #[allow(dead_code)]
    pub backup_filename: Option<String>,
}

pub async fn download_and_install_plugin(
    state: &State,
    server: &Server,
    settings: &ExtensionSettingsData,
    req: InstallRequest,
) -> Result<InstallResult, anyhow::Error> {
    let verified = download_verified_jar(
        &req.download_url,
        &settings.allowed_extra_hosts,
        req.allow_any_https,
        settings.max_download_bytes(),
    )
    .await?;

    let plugin_meta = parse_jar_metadata(&verified.bytes);
    let mut target_filename = sanitize_plugin_filename(&req.filename)?;
    if target_filename.to_ascii_lowercase().ends_with(".jar.disabled") {
        target_filename = target_filename[..target_filename.len() - ".disabled".len()].to_string();
    }

    let wings = server
        .node
        .fetch_cached(&state.database)
        .await?
        .api_client(&state.database)
        .await?;
    let detection = get_server_config_dto(state, server, false).await?;
    let target_dir = detection.target_dir.as_str();
    ensure_target_dir(&wings, server.uuid, target_dir).await?;

    // Track previous metadata for rollback history
    let mut prev_filename: Option<String> = None;
    let mut prev_version_id: Option<String> = None;
    let mut prev_version_number: Option<String> = None;
    let mut prev_download_url: Option<String> = None;
    let mut backup_filename: Option<String> = None;
    let mut pinned = false;

    let _guard = lock_server(server.uuid).await;

    let old_name = req
        .replace_filename
        .as_deref()
        .map(validate_existing_filename)
        .transpose()?;

    if let Some(old_name) = &old_name {
        prev_filename = Some(old_name.clone());
        // a disabled plugin stays disabled after update
        if old_name.to_ascii_lowercase().ends_with(".disabled") {
            target_filename.push_str(".disabled");
        }

        if let Ok(Some(row)) = sqlx::query(
            r#"
            SELECT version_id, version_number, download_url, pinned
            FROM dev_adi_plugin_installer_installed
            WHERE server_uuid = $1 AND filename = $2
            "#,
        )
        .bind(server.uuid)
        .bind(old_name)
        .fetch_optional(state.database.read())
        .await
        {
            prev_version_id = row.try_get("version_id").ok().flatten();
            prev_version_number = row.try_get("version_number").ok().flatten();
            prev_download_url = row.try_get("download_url").ok().flatten();
            pinned = row.try_get("pinned").unwrap_or(false);
        }
    }
    let enabled = !target_filename.to_ascii_lowercase().ends_with(".disabled");

    ensure_not_ignored(server, target_dir, &target_filename, false)?;
    if let Some(old) = &old_name {
        ensure_not_ignored(server, target_dir, old, false)?;
    }
    let existing = existing_names(&wings, server, target_dir).await?;
    if old_name.as_ref().is_some_and(|o| !existing.contains(o)) {
        return Err(http_err(
            StatusCode::CONFLICT,
            "The plugin being replaced is no longer installed. Refresh and retry.",
        ));
    }
    if existing.contains(&target_filename) && old_name.as_ref() != Some(&target_filename) {
        return Err(http_err(
            StatusCode::CONFLICT,
            "A file with this name already exists. Update or remove it first.",
        ));
    }

    // 1. write new JAR to a temp name, old file untouched
    let tmp_name = format!(".pi-tmp-{}", Uuid::new_v4());
    let reader = wings_api::client::AsyncRequestReader::new(Cursor::new(verified.bytes));
    if let Err(e) = wings
        .post_servers_server_files_write(
            server.uuid,
            reader,
            &wings_api::servers_server_files_write::post::Query {
                file: Some(format!("{target_dir}/{tmp_name}").into()),
                user: Some(req.actor_uuid),
                ignored: server.subuser_ignored_files.clone(),
                ..Default::default()
            },
        )
        .await
    {
        delete_file(&wings, server.uuid, target_dir, &tmp_name).await;
        return Err(http_err(
            StatusCode::BAD_GATEWAY,
            format!("Failed writing plugin to server: {e:?}"),
        ));
    }

    // 2. move old file aside
    let mut aside: Option<(String, String)> = None;
    if let Some(old) = old_name.as_ref().filter(|o| existing.contains(*o)) {
        let bak = format!("{old}.{}.bak", Utc::now().timestamp_millis());
        let bak_path = format!(".pi-backups/{bak}");
        if let Err(e) = rename_file(&wings, server.uuid, target_dir, old, &bak_path).await {
            delete_file(&wings, server.uuid, target_dir, &tmp_name).await;
            return Err(e);
        }
        aside = Some((old.clone(), bak));
    }

    // 3. move new file into place, restore old one on failure
    if let Err(e) = rename_file(&wings, server.uuid, target_dir, &tmp_name, &target_filename).await {
        if let Some((old, bak)) = &aside {
            let from = format!(".pi-backups/{bak}");
            if let Err(restore) = rename_file(&wings, server.uuid, target_dir, &from, old).await {
                tracing::error!(server = %server.uuid, backup = %bak, error = %restore, "failed to restore plugin backup");
            }
        }
        delete_file(&wings, server.uuid, target_dir, &tmp_name).await;
        return Err(e);
    }

    if let Some((old, bak)) = aside {
        if settings.backup_before_update {
            backup_filename = Some(bak);
        } else {
            delete_file(&wings, server.uuid, target_dir, &format!(".pi-backups/{bak}")).await;
        }
        if old != target_filename {
            let _ = sqlx::query(
                "DELETE FROM dev_adi_plugin_installer_installed WHERE server_uuid = $1 AND filename = $2",
            )
            .bind(server.uuid)
            .bind(&old)
            .execute(state.database.write())
            .await;
        }
    }

    let display_name = if !req.project_name.trim().is_empty() {
        req.project_name.clone()
    } else {
        plugin_meta
            .name
            .clone()
            .unwrap_or_else(|| target_filename.trim_end_matches(".jar").to_string())
    };
    let meta_json = serde_json::to_value(&plugin_meta).unwrap_or_else(|_| serde_json::json!({}));

    sqlx::query(
        r#"
        INSERT INTO dev_adi_plugin_installer_installed (
            server_uuid, filename, enabled, source, project_id, project_slug,
            project_name, project_url, icon_url, version_id, version_number,
            download_url, sha1, sha256, sha512, curseforge_fingerprint,
            update_available, latest_version_id, latest_version_number,
            latest_download_url, latest_filename, latest_changelog,
            plugin_meta, installed_by, installed_at, updated_at
        )
        VALUES (
            $1, $2, $18, $3, $4, $5,
            $6, $7, $8, $9, $10,
            $11, $12, $13, $14, $15,
            FALSE, NULL, NULL,
            NULL, NULL, NULL,
            $16, $17, now(), now()
        )
        ON CONFLICT (server_uuid, filename) DO UPDATE SET
            enabled = EXCLUDED.enabled,
            source = EXCLUDED.source,
            project_id = EXCLUDED.project_id,
            project_slug = EXCLUDED.project_slug,
            project_name = EXCLUDED.project_name,
            project_url = EXCLUDED.project_url,
            icon_url = EXCLUDED.icon_url,
            version_id = EXCLUDED.version_id,
            version_number = EXCLUDED.version_number,
            download_url = EXCLUDED.download_url,
            sha1 = EXCLUDED.sha1,
            sha256 = EXCLUDED.sha256,
            sha512 = EXCLUDED.sha512,
            curseforge_fingerprint = EXCLUDED.curseforge_fingerprint,
            update_available = FALSE,
            latest_version_id = NULL,
            latest_version_number = NULL,
            latest_download_url = NULL,
            latest_filename = NULL,
            latest_changelog = NULL,
            plugin_meta = EXCLUDED.plugin_meta,
            installed_by = EXCLUDED.installed_by,
            updated_at = now()
        "#,
    )
    .bind(server.uuid)
    .bind(&target_filename)
    .bind(req.source.as_str())
    .bind(&req.project_id)
    .bind(&req.project_slug)
    .bind(&display_name)
    .bind(&req.project_url)
    .bind(&req.icon_url)
    .bind(&req.version_id)
    .bind(&req.version_number)
    .bind(&req.download_url)
    .bind(&verified.sha1)
    .bind(&verified.sha256)
    .bind(&verified.sha512)
    .bind(verified.curseforge_fingerprint as i64)
    .bind(&meta_json)
    .bind(req.actor_uuid)
    .bind(enabled)
    .execute(state.database.write())
    .await?;

    if pinned {
        sqlx::query(
            "UPDATE dev_adi_plugin_installer_installed SET pinned = TRUE WHERE server_uuid = $1 AND filename = $2",
        )
        .bind(server.uuid)
        .bind(&target_filename)
        .execute(state.database.write())
        .await?;
    }

    let _ = sqlx::query(
        r#"
        INSERT INTO dev_adi_plugin_installer_history (
            server_uuid, action, source, project_id, project_name,
            filename, previous_filename, previous_version_id, previous_version_number,
            previous_download_url, new_version_id, new_version_number, new_download_url,
            backup_filename, actor_uuid
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
        "#,
    )
    .bind(server.uuid)
    .bind(req.action)
    .bind(req.source.as_str())
    .bind(&req.project_id)
    .bind(&display_name)
    .bind(&target_filename)
    .bind(&prev_filename)
    .bind(&prev_version_id)
    .bind(&prev_version_number)
    .bind(&prev_download_url)
    .bind(&req.version_id)
    .bind(&req.version_number)
    .bind(&req.download_url)
    .bind(&backup_filename)
    .bind(req.actor_uuid)
    .execute(state.database.write())
    .await;

    mark_dirty(state, server.uuid, true).await;

    Ok(InstallResult {
        filename: target_filename,
        plugin_meta,
        sha256: verified.sha256,
        replaced_filename: prev_filename,
        backup_filename,
    })
}

pub async fn record_history(
    state: &State,
    server_uuid: Uuid,
    action: &str,
    source: PluginSource,
    project_id: Option<&str>,
    project_name: &str,
    filename: &str,
    actor_uuid: Uuid,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO dev_adi_plugin_installer_history (
            server_uuid, action, source, project_id, project_name, filename, actor_uuid
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(server_uuid)
    .bind(action)
    .bind(source.as_str())
    .bind(project_id)
    .bind(project_name)
    .bind(filename)
    .bind(actor_uuid)
    .execute(state.database.write())
    .await;
}

pub async fn list_installed_plugins(
    state: &State,
    server: &Server,
    settings: &ExtensionSettingsData,
    identify_unknown: bool,
) -> Result<Vec<InstalledPluginDto>, anyhow::Error> {
    let wings = server
        .node
        .fetch_cached(&state.database)
        .await?
        .api_client(&state.database)
        .await?;
    let detection = get_server_config_dto(state, server, false).await.ok();
    let target_dir = detection
        .as_ref()
        .map(|d| d.target_dir.as_str())
        .unwrap_or("/plugins");
    let entries = list_dir_names(&wings, server, target_dir).await?;

    let mut folders: HashMap<String, String> = HashMap::new();
    let mut jar_files: Vec<(String, u64, bool)> = Vec::new();
    for entry in entries {
        if entry.name.starts_with('.') {
            continue;
        }
        if entry.directory {
            folders.insert(normalize_plugin_key(&entry.name), entry.name.to_string());
            continue;
        }
        let lower = entry.name.to_ascii_lowercase();
        if lower.ends_with(".jar") {
            jar_files.push((entry.name.to_string(), entry.size, true));
        } else if lower.ends_with(".jar.disabled") {
            jar_files.push((entry.name.to_string(), entry.size, false));
        }
    }

    let db_rows = sqlx::query(
        r#"
        SELECT id, filename, enabled, source, project_id, project_slug, project_name,
               project_url, icon_url, version_id, version_number, pinned,
               update_available, latest_version_id, latest_version_number,
               latest_download_url, latest_filename, latest_changelog,
               plugin_meta, installed_at, updated_at, sha1, sha256, curseforge_fingerprint
        FROM dev_adi_plugin_installer_installed
        WHERE server_uuid = $1
        "#,
    )
    .bind(server.uuid)
    .fetch_all(state.database.read())
    .await?;

    struct DbRecord {
        id: Uuid,
        source: PluginSource,
        project_id: Option<String>,
        project_slug: Option<String>,
        project_name: String,
        project_url: Option<String>,
        icon_url: Option<String>,
        version_id: Option<String>,
        version_number: Option<String>,
        pinned: bool,
        update_available: bool,
        latest_version_id: Option<String>,
        latest_version_number: Option<String>,
        latest_download_url: Option<String>,
        latest_filename: Option<String>,
        latest_changelog: Option<String>,
        plugin_meta: JarPluginMeta,
        installed_at: Option<DateTime<Utc>>,
        updated_at: Option<DateTime<Utc>>,
    }

    let mut db_map: HashMap<String, DbRecord> = HashMap::new();
    for r in db_rows {
        let filename: String = r.try_get("filename")?;
        let source_str: String = r.try_get("source").unwrap_or_default();
        let meta_val: serde_json::Value = r
            .try_get("plugin_meta")
            .unwrap_or_else(|_| serde_json::json!({}));
        let plugin_meta: JarPluginMeta = serde_json::from_value(meta_val).unwrap_or_default();
        db_map.insert(
            filename,
            DbRecord {
                id: r.try_get("id")?,
                source: PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown),
                project_id: r.try_get("project_id").ok().flatten(),
                project_slug: r.try_get("project_slug").ok().flatten(),
                project_name: r
                    .try_get("project_name")
                    .unwrap_or_else(|_| "Unknown".to_string()),
                project_url: r.try_get("project_url").ok().flatten(),
                icon_url: r.try_get("icon_url").ok().flatten(),
                version_id: r.try_get("version_id").ok().flatten(),
                version_number: r.try_get("version_number").ok().flatten(),
                pinned: r.try_get("pinned").unwrap_or(false),
                update_available: r.try_get("update_available").unwrap_or(false),
                latest_version_id: r.try_get("latest_version_id").ok().flatten(),
                latest_version_number: r.try_get("latest_version_number").ok().flatten(),
                latest_download_url: r.try_get("latest_download_url").ok().flatten(),
                latest_filename: r.try_get("latest_filename").ok().flatten(),
                latest_changelog: r.try_get("latest_changelog").ok().flatten(),
                plugin_meta,
                installed_at: r.try_get("installed_at").ok(),
                updated_at: r.try_get("updated_at").ok(),
            },
        );
    }

    // Identify manually uploaded JARs via Wings fingerprints if requested
    let untracked: Vec<String> = jar_files
        .iter()
        .filter(|(name, _, _)| {
            db_map
                .get(name)
                .is_none_or(|r| r.source == PluginSource::Unknown)
        })
        .map(|(name, _, _)| name.clone())
        .collect();

    if identify_unknown && !untracked.is_empty() {
        let paths: Vec<compact_str::CompactString> = untracked
            .iter()
            .take(50)
            .map(|n| format!("{target_dir}/{n}").into())
            .collect();

        let detection = get_server_config_dto(state, server, false).await.ok();
        let platform = detection.as_ref().and_then(|d| d.effective_platform.as_deref());
        let mc_ver = detection
            .as_ref()
            .and_then(|d| d.effective_mc_version.as_deref());

        let mut sha1_by_file: HashMap<String, String> = HashMap::new();
        let mut sha256_by_file: HashMap<String, String> = HashMap::new();
        let mut cf_by_file: HashMap<String, u32> = HashMap::new();

        if let Ok(fp) = wings
            .get_servers_server_files_fingerprints(
                server.uuid,
                &wings_api::servers_server_files_fingerprints::get::Query {
                    algorithm: Some(wings_api::Algorithm::Sha1),
                    files: Some(paths.clone()),
                    ignored: server.subuser_ignored_files.clone(),
                    ..Default::default()
                },
            )
            .await
        {
            for (path, hash) in fp.fingerprints {
                if let Some(name) = path.rsplit('/').next() {
                    sha1_by_file.insert(name.to_string(), hash.to_string());
                }
            }
        }

        if settings.enable_hangar
            && let Ok(fp) = wings
                .get_servers_server_files_fingerprints(
                    server.uuid,
                    &wings_api::servers_server_files_fingerprints::get::Query {
                        algorithm: Some(wings_api::Algorithm::Sha256),
                        files: Some(paths.clone()),
                        ignored: server.subuser_ignored_files.clone(),
                        ..Default::default()
                    },
                )
                .await
        {
            for (path, hash) in fp.fingerprints {
                if let Some(name) = path.rsplit('/').next() {
                    sha256_by_file.insert(name.to_string(), hash.to_string());
                }
            }
        }

        if settings.is_curseforge_available()
            && let Ok(fp) = wings
                .get_servers_server_files_fingerprints(
                    server.uuid,
                    &wings_api::servers_server_files_fingerprints::get::Query {
                        algorithm: Some(wings_api::Algorithm::Curseforge),
                        files: Some(paths),
                        ignored: server.subuser_ignored_files.clone(),
                        ..Default::default()
                    },
                )
                .await
        {
            for (path, hash) in fp.fingerprints {
                if let (Some(name), Ok(num)) = (path.rsplit('/').next(), hash.parse::<u32>()) {
                    cf_by_file.insert(name.to_string(), num);
                }
            }
        }

        let sha1s: Vec<String> = sha1_by_file.values().cloned().collect();
        let sha256s: Vec<String> = sha256_by_file.values().cloned().collect();
        let cfs: Vec<u32> = cf_by_file.values().copied().collect();

        let http = build_http_client()?;
        let found = identify_by_hashes(&http, settings, &sha1s, &sha256s, &cfs, platform, mc_ver)
            .await;

        for fname in untracked.iter().take(50) {
            let matched = sha1_by_file
                .get(fname)
                .and_then(|h| found.get(h))
                .or_else(|| sha256_by_file.get(fname).and_then(|h| found.get(h)))
                .or_else(|| cf_by_file.get(fname).and_then(|h| found.get(&h.to_string())));

            if let Some(m) = matched {
                let enabled = !fname.to_ascii_lowercase().ends_with(".disabled");
                let update_available = m.latest_version_id.is_some();
                let _ = sqlx::query(
                    r#"
                    INSERT INTO dev_adi_plugin_installer_installed (
                        server_uuid, filename, enabled, source, project_id, project_slug,
                        project_name, project_url, icon_url, version_id, version_number,
                        sha1, sha256, curseforge_fingerprint,
                        update_available, latest_version_id, latest_version_number,
                        latest_download_url, latest_filename, latest_changelog, updated_at
                    )
                    VALUES (
                        $1, $2, $3, $4, $5, $6,
                        $7, $8, $9, $10, $11,
                        $12, $13, $14,
                        $15, $16, $17,
                        $18, $19, $20, now()
                    )
                    ON CONFLICT (server_uuid, filename) DO UPDATE SET
                        enabled = EXCLUDED.enabled,
                        source = EXCLUDED.source,
                        project_id = EXCLUDED.project_id,
                        project_slug = EXCLUDED.project_slug,
                        project_name = EXCLUDED.project_name,
                        project_url = EXCLUDED.project_url,
                        icon_url = EXCLUDED.icon_url,
                        version_id = EXCLUDED.version_id,
                        version_number = EXCLUDED.version_number,
                        update_available = EXCLUDED.update_available,
                        latest_version_id = EXCLUDED.latest_version_id,
                        latest_version_number = EXCLUDED.latest_version_number,
                        latest_download_url = EXCLUDED.latest_download_url,
                        latest_filename = EXCLUDED.latest_filename,
                        latest_changelog = EXCLUDED.latest_changelog,
                        updated_at = now()
                    "#,
                )
                .bind(server.uuid)
                .bind(fname)
                .bind(enabled)
                .bind(m.source.as_str())
                .bind(&m.project_id)
                .bind(&m.project_slug)
                .bind(&m.project_name)
                .bind(&m.project_url)
                .bind(&m.icon_url)
                .bind(&m.version_id)
                .bind(&m.version_number)
                .bind(sha1_by_file.get(fname))
                .bind(sha256_by_file.get(fname))
                .bind(cf_by_file.get(fname).map(|v| *v as i64))
                .bind(update_available)
                .bind(&m.latest_version_id)
                .bind(&m.latest_version_number)
                .bind(&m.latest_download_url)
                .bind(&m.latest_filename)
                .bind(&m.latest_changelog)
                .execute(state.database.write())
                .await;

                db_map.insert(
                    fname.clone(),
                    DbRecord {
                        id: Uuid::new_v4(),
                        source: m.source,
                        project_id: Some(m.project_id.clone()),
                        project_slug: Some(m.project_slug.clone()),
                        project_name: m.project_name.clone(),
                        project_url: Some(m.project_url.clone()),
                        icon_url: m.icon_url.clone(),
                        version_id: Some(m.version_id.clone()),
                        version_number: Some(m.version_number.clone()),
                        pinned: false,
                        update_available,
                        latest_version_id: m.latest_version_id.clone(),
                        latest_version_number: m.latest_version_number.clone(),
                        latest_download_url: m.latest_download_url.clone(),
                        latest_filename: m.latest_filename.clone(),
                        latest_changelog: m.latest_changelog.clone(),
                        plugin_meta: JarPluginMeta::default(),
                        installed_at: Some(Utc::now()),
                        updated_at: Some(Utc::now()),
                    },
                );
            }
        }
    }

    // Prune DB rows for files that no longer exist on disk
    let present_names: HashSet<&str> = jar_files.iter().map(|(n, _, _)| n.as_str()).collect();
    for stale_name in db_map.keys().filter(|k| !present_names.contains(k.as_str())) {
        let _ = sqlx::query(
            "DELETE FROM dev_adi_plugin_installer_installed WHERE server_uuid = $1 AND filename = $2",
        )
        .bind(server.uuid)
        .bind(stale_name)
        .execute(state.database.write())
        .await;
    }

    let mut out = Vec::with_capacity(jar_files.len());
    for (filename, file_size, enabled) in jar_files {
        let rec = db_map.remove(&filename);
        let fallback_name = filename
            .trim_end_matches(".disabled")
            .trim_end_matches(".jar")
            .to_string();

        let (project_name, plugin_meta) = match &rec {
            Some(r) => (r.project_name.clone(), r.plugin_meta.clone()),
            None => (fallback_name.clone(), JarPluginMeta::default()),
        };

        let meta_name_key = plugin_meta
            .name
            .as_deref()
            .map(normalize_plugin_key);
        let folder_name = meta_name_key
            .and_then(|k| folders.get(&k).cloned())
            .or_else(|| folders.get(&normalize_plugin_key(&project_name)).cloned())
            .or_else(|| folders.get(&normalize_plugin_key(&fallback_name)).cloned());

        let dto = InstalledPluginDto {
            id: rec.as_ref().map(|r| r.id),
            filename,
            enabled,
            file_size,
            source: rec.as_ref().map_or(PluginSource::Unknown, |r| r.source),
            project_id: rec.as_ref().and_then(|r| r.project_id.clone()),
            project_slug: rec.as_ref().and_then(|r| r.project_slug.clone()),
            project_name,
            project_url: rec.as_ref().and_then(|r| r.project_url.clone()),
            icon_url: rec.as_ref().and_then(|r| r.icon_url.clone()),
            version_id: rec.as_ref().and_then(|r| r.version_id.clone()),
            version_number: rec
                .as_ref()
                .and_then(|r| r.version_number.clone())
                .or_else(|| plugin_meta.version.clone()),
            pinned: rec.as_ref().is_some_and(|r| r.pinned),
            update_available: rec.as_ref().is_some_and(|r| r.update_available),
            latest_version_id: rec.as_ref().and_then(|r| r.latest_version_id.clone()),
            latest_version_number: rec.as_ref().and_then(|r| r.latest_version_number.clone()),
            latest_download_url: rec.as_ref().and_then(|r| r.latest_download_url.clone()),
            latest_filename: rec.as_ref().and_then(|r| r.latest_filename.clone()),
            latest_changelog: rec.as_ref().and_then(|r| r.latest_changelog.clone()),
            plugin_meta,
            config_folder_exists: folder_name.is_some(),
            config_folder_name: folder_name,
            installed_at: rec.as_ref().and_then(|r| r.installed_at),
            updated_at: rec.as_ref().and_then(|r| r.updated_at),
        };
        out.push(dto);
    }

    out.sort_by(|a, b| {
        b.update_available
            .cmp(&a.update_available)
            .then_with(|| a.project_name.to_lowercase().cmp(&b.project_name.to_lowercase()))
    });

    Ok(out)
}

pub async fn check_updates_for_server_uuid(
    state: &State,
    settings: &ExtensionSettingsData,
    server_uuid: Uuid,
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<u64, anyhow::Error> {
    let rows = sqlx::query(
        r#"
        SELECT filename, source, project_id, version_id, version_number, pinned
        FROM dev_adi_plugin_installer_installed
        WHERE server_uuid = $1 AND project_id IS NOT NULL AND pinned = FALSE
        "#,
    )
    .bind(server_uuid)
    .fetch_all(state.database.read())
    .await?;

    let http = build_http_client()?;
    let mut updates_found = 0u64;

    for row in rows {
        let filename: String = row.try_get("filename")?;
        let source_str: String = row.try_get("source").unwrap_or_default();
        let Some(project_id) = row.try_get::<Option<String>, _>("project_id").ok().flatten() else {
            continue;
        };
        let current_vid: Option<String> = row.try_get("version_id").ok().flatten();
        let source = PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown);
        if source == PluginSource::Unknown || source == PluginSource::Url {
            continue;
        }

        let Ok(versions) =
            get_project_versions(&http, settings, source, &project_id, platform, mc_version).await
        else {
            continue;
        };

        let Some(best) = pick_best_compatible_version(&versions) else {
            continue;
        };

        let is_newer = current_vid.as_deref() != Some(best.id.as_str());
        if is_newer {
            updates_found += 1;
            let _ = sqlx::query(
                r#"
                UPDATE dev_adi_plugin_installer_installed SET
                    update_available = TRUE,
                    latest_version_id = $3,
                    latest_version_number = $4,
                    latest_download_url = $5,
                    latest_filename = $6,
                    latest_changelog = $7,
                    updated_at = now()
                WHERE server_uuid = $1 AND filename = $2
                "#,
            )
            .bind(server_uuid)
            .bind(&filename)
            .bind(&best.id)
            .bind(&best.version_number)
            .bind(&best.download_url)
            .bind(&best.filename)
            .bind(&best.changelog)
            .execute(state.database.write())
            .await;
        } else {
            let _ = sqlx::query(
                r#"
                UPDATE dev_adi_plugin_installer_installed SET
                    update_available = FALSE,
                    latest_version_id = NULL,
                    latest_version_number = NULL,
                    latest_download_url = NULL,
                    latest_filename = NULL,
                    latest_changelog = NULL,
                    updated_at = now()
                WHERE server_uuid = $1 AND filename = $2
                "#,
            )
            .bind(server_uuid)
            .bind(&filename)
            .execute(state.database.write())
            .await;
        }
    }

    let _ = sqlx::query(
        r#"
        INSERT INTO dev_adi_plugin_installer_server_config (server_uuid, last_update_check_at, updated_at)
        VALUES ($1, now(), now())
        ON CONFLICT (server_uuid) DO UPDATE SET
            last_update_check_at = now(),
            updated_at = now()
        "#,
    )
    .bind(server_uuid)
    .execute(state.database.write())
    .await;

    Ok(updates_found)
}

pub async fn run_background_update_check(state: State) -> Result<(), anyhow::Error> {
    let settings = load_settings(&state).await?;
    if !settings.background_update_checks {
        return Ok(());
    }

    // forget servers that no longer exist
    for table in [
        "dev_adi_plugin_installer_installed",
        "dev_adi_plugin_installer_history",
        "dev_adi_plugin_installer_server_config",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} t WHERE NOT EXISTS (SELECT 1 FROM servers s WHERE s.uuid = t.server_uuid)"
        )))
        .execute(state.database.write())
        .await?;
    }

    let servers = sqlx::query(
        r#"
        SELECT c.server_uuid,
               COALESCE(NULLIF(c.override_platform, ''), c.detected_platform) AS platform,
               COALESCE(NULLIF(c.override_mc_version, ''), c.detected_mc_version) AS mc_version
        FROM dev_adi_plugin_installer_server_config c
        WHERE (c.last_update_check_at IS NULL OR c.last_update_check_at < now() - INTERVAL '6 hours')
          AND EXISTS (
              SELECT 1 FROM dev_adi_plugin_installer_installed i
              WHERE i.server_uuid = c.server_uuid AND i.project_id IS NOT NULL AND i.pinned = FALSE
          )
        ORDER BY c.last_update_check_at ASC NULLS FIRST
        LIMIT 250
        "#,
    )
    .fetch_all(state.database.read())
    .await?;

    futures_util::stream::iter(servers)
        .for_each_concurrent(4, |row| {
            let (state, settings) = (&state, &settings);
            async move {
                let Ok(server_uuid) = row.try_get::<Uuid, _>("server_uuid") else {
                    return;
                };
                let platform: Option<String> = row.try_get("platform").ok().flatten();
                let mc_version: Option<String> = row.try_get("mc_version").ok().flatten();

                match check_updates_for_server_uuid(
                    state,
                    settings,
                    server_uuid,
                    platform.as_deref(),
                    mc_version.as_deref(),
                )
                .await
                {
                    Ok(count) if count > 0 => {
                        tracing::info!(%server_uuid, updates = count, "plugin installer background update check found updates");
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::warn!(%server_uuid, error = %err, "background plugin update check failed for server");
                    }
                }
            }
        })
        .await;

    Ok(())
}

pub async fn list_history(
    state: &State,
    server_uuid: Uuid,
    limit: i64,
) -> Result<Vec<HistoryEntryDto>, anyhow::Error> {
    let rows = sqlx::query(
        r#"
        SELECT id, action, source, project_id, project_name, filename,
               previous_filename, previous_version_id, previous_version_number,
               previous_download_url, new_version_id, new_version_number,
               backup_filename, actor_uuid, created_at
        FROM dev_adi_plugin_installer_history
        WHERE server_uuid = $1
        ORDER BY created_at DESC
        LIMIT $2
        "#,
    )
    .bind(server_uuid)
    .bind(limit.clamp(1, 200))
    .fetch_all(state.database.read())
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let source_str: String = r.try_get("source").unwrap_or_default();
        let backup: Option<String> = r.try_get("backup_filename").ok().flatten();
        let prev_url: Option<String> = r.try_get("previous_download_url").ok().flatten();
        out.push(HistoryEntryDto {
            id: r.try_get("id")?,
            action: r.try_get("action")?,
            source: PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown),
            project_id: r.try_get("project_id").ok().flatten(),
            project_name: r.try_get("project_name")?,
            filename: r.try_get("filename")?,
            previous_filename: r.try_get("previous_filename").ok().flatten(),
            previous_version_id: r.try_get("previous_version_id").ok().flatten(),
            previous_version_number: r.try_get("previous_version_number").ok().flatten(),
            new_version_id: r.try_get("new_version_id").ok().flatten(),
            new_version_number: r.try_get("new_version_number").ok().flatten(),
            can_rollback: backup.is_some() || prev_url.is_some(),
            actor_uuid: r.try_get("actor_uuid").ok().flatten(),
            created_at: r.try_get("created_at")?,
        });
    }
    Ok(out)
}
