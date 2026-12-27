use shared::State;
use utoipa_axum::router::OpenApiRouter;

mod sources {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use serde::Serialize;
    use shared::{
        GetState,
        models::user::GetPermissionManager,
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct Response {
        modrinth: bool,
        curseforge: bool,
        curseforge_configured: bool,
        hangar: bool,
        spigot: bool,
        direct_url: bool,
        max_download_size_mb: u64,
        backup_before_update: bool,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn get_route(state: GetState, permissions: GetPermissionManager) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let s = crate::service::load_settings(&state).await?;
        ApiResponse::new_serialized(Response {
            modrinth: s.enable_modrinth,
            curseforge: s.is_curseforge_available(),
            curseforge_configured: !s.curseforge_api_key.trim().is_empty(),
            hangar: s.enable_hangar,
            spigot: s.enable_spigot,
            direct_url: s.enable_direct_url,
            max_download_size_mb: s.max_download_size_mb,
            backup_before_update: s.backup_before_update,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod detect {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::models::ServerDetectionDto;
    use axum::extract::Query;
    use serde::Deserialize;
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };

    #[derive(Deserialize)]
    pub struct Params {
        #[serde(default)]
        refresh: bool,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = ServerDetectionDto)))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let dto = crate::service::get_server_config_dto(&state, &server.0, params.refresh).await?;
        ApiResponse::new_serialized(dto).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod game_versions {
    use super::State;
    use crate::security::build_http_client;
    use serde::Serialize;
    use shared::{
        GetState,
        models::user::GetPermissionManager,
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;
    use utoipa_axum::{router::OpenApiRouter, routes};

    #[derive(ToSchema, Serialize)]
    struct Response {
        versions: Vec<String>,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn get_route(
        _state: GetState,
        permissions: GetPermissionManager,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let http = build_http_client()?;
        let versions = crate::providers::modrinth::game_versions(&http).await?;
        ApiResponse::new_serialized(Response { versions }).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod override_cfg {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::models::ServerDetectionDto;
    use serde::Deserialize;
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::GetPermissionManager,
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        platform: Option<String>,
        mc_version: Option<String>,
    }

    #[utoipa::path(put, path = "/", responses((status = OK, body = ServerDetectionDto)), request_body = inline(Payload))]
    pub async fn put_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;

        let platform = data
            .platform
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let mc_version = data
            .mc_version
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        sqlx::query(
            r#"
            INSERT INTO dev_adi_plugin_installer_server_config
                (server_uuid, override_platform, override_mc_version, updated_at)
            VALUES ($1, $2, $3, now())
            ON CONFLICT (server_uuid) DO UPDATE SET
                override_platform = EXCLUDED.override_platform,
                override_mc_version = EXCLUDED.override_mc_version,
                updated_at = now()
            "#,
        )
        .bind(server.uuid)
        .bind(&platform)
        .bind(&mc_version)
        .execute(state.database.write())
        .await?;

        activity_logger
            .log(
                "server:plugin.override",
                serde_json::json!({
                    "platform": platform,
                    "mc_version": mc_version,
                }),
            )
            .await;

        let dto = crate::service::get_server_config_dto(&state, &server.0, false).await?;
        ApiResponse::new_serialized(dto).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(put_route))
            .with_state(state.clone())
    }
}

mod search {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{PluginSource, SearchPageResult, SearchQuery},
        providers::search_plugins,
        security::build_http_client,
    };
    use axum::extract::Query;
    use serde::Deserialize;
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use std::str::FromStr;

    #[derive(Deserialize)]
    pub struct Params {
        #[serde(default)]
        query: String,
        source: Option<String>,
        platform: Option<String>,
        mc_version: Option<String>,
        category: Option<String>,
        #[serde(default = "default_sort")]
        sort: String,
        #[serde(default = "default_limit")]
        limit: u32,
        #[serde(default)]
        offset: u32,
    }

    fn default_sort() -> String {
        "relevance".to_string()
    }

    fn default_limit() -> u32 {
        18
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = SearchPageResult)))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        _server: GetServer,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let settings = crate::service::load_settings(&state).await?;
        let http = build_http_client()?;
        let source = params
            .source
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .and_then(|s| PluginSource::from_str(s).ok())
            .filter(|s| *s != PluginSource::Unknown);

        let q = SearchQuery {
            query: params.query,
            platform: params.platform.filter(|s| !s.trim().is_empty() && s != "any"),
            mc_version: params.mc_version.filter(|s| !s.trim().is_empty() && s != "any"),
            category: params.category.filter(|s| !s.trim().is_empty() && s != "all"),
            sort: params.sort,
            limit: params.limit.clamp(1, 50),
            offset: params.offset,
        };

        let result = search_plugins(&http, &settings, source, &q).await;
        ApiResponse::new_serialized(result).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod project {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{PluginDetails, PluginSource},
        providers::get_project_details,
        security::{build_http_client, http_err},
    };
    use axum::{extract::Query, http::StatusCode};
    use serde::Deserialize;
    use shared::{
        GetState,
        models::user::GetPermissionManager,
        response::{ApiResponse, ApiResponseResult},
    };
    use std::str::FromStr;

    #[derive(Deserialize)]
    pub struct Params {
        source: String,
        id: String,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = PluginDetails)))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let source = PluginSource::from_str(&params.source).unwrap_or(PluginSource::Unknown);
        if source == PluginSource::Unknown {
            return Err(http_err(StatusCode::BAD_REQUEST, "Unknown plugin source.").into());
        }
        let settings = crate::service::load_settings(&state).await?;
        let http = build_http_client()?;
        let details = get_project_details(&http, &settings, source, &params.id).await?;
        ApiResponse::new_serialized(details).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod versions {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{PluginSource, PluginVersion},
        providers::get_project_versions,
        security::{build_http_client, http_err},
    };
    use axum::{extract::Query, http::StatusCode};
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use std::str::FromStr;
    use utoipa::ToSchema;

    #[derive(Deserialize)]
    pub struct Params {
        source: String,
        id: String,
        platform: Option<String>,
        mc_version: Option<String>,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        versions: Vec<PluginVersion>,
        recommended_version_id: Option<String>,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let source = PluginSource::from_str(&params.source).unwrap_or(PluginSource::Unknown);
        if source == PluginSource::Unknown {
            return Err(http_err(StatusCode::BAD_REQUEST, "Unknown plugin source.").into());
        }
        let settings = crate::service::load_settings(&state).await?;
        let http = build_http_client()?;

        let detection = crate::service::get_server_config_dto(&state, &server.0, false)
            .await
            .ok();
        let platform = params
            .platform
            .filter(|s| !s.trim().is_empty() && s != "any")
            .or_else(|| detection.as_ref().and_then(|d| d.effective_platform.clone()));
        let mc_version = params
            .mc_version
            .filter(|s| !s.trim().is_empty() && s != "any")
            .or_else(|| {
                detection
                    .as_ref()
                    .and_then(|d| d.effective_mc_version.clone())
            });

        let versions = get_project_versions(
            &http,
            &settings,
            source,
            &params.id,
            platform.as_deref(),
            mc_version.as_deref(),
        )
        .await?;
        let recommended_version_id =
            crate::providers::pick_best_compatible_version(&versions).map(|v| v.id.clone());

        ApiResponse::new_serialized(Response {
            versions,
            recommended_version_id,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod installed {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::models::InstalledPluginDto;
    use axum::extract::Query;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(Deserialize)]
    pub struct Params {
        #[serde(default)]
        identify: bool,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        plugins: Vec<InstalledPluginDto>,
        updates_count: usize,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let settings = crate::service::load_settings(&state).await?;
        let plugins =
            crate::service::list_installed_plugins(&state, &server.0, &settings, params.identify)
                .await?;
        let updates_count = plugins
            .iter()
            .filter(|p| p.update_available && !p.pinned)
            .count();

        ApiResponse::new_serialized(Response {
            plugins,
            updates_count,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod install {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{JarPluginMeta, PluginSource},
        providers::{get_project_details, get_project_versions, pick_best_compatible_version},
        security::{build_http_client, http_err},
        service::{InstallRequest, download_and_install_plugin},
    };
    use axum::http::StatusCode;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use std::str::FromStr;
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        source: String,
        project_id: String,
        version_id: Option<String>,
        replace_filename: Option<String>,
        #[serde(default)]
        dependencies: Vec<InstallDep>,
    }

    #[derive(ToSchema, Deserialize)]
    pub struct InstallDep {
        source: String,
        project_id: String,
        version_id: Option<String>,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        filename: String,
        version_number: String,
        project_name: String,
        sha256: String,
        plugin_meta: JarPluginMeta,
        installed_dependencies: Vec<String>,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.install")?;
        let source = PluginSource::from_str(&data.source).unwrap_or(PluginSource::Unknown);
        if source == PluginSource::Unknown {
            return Err(http_err(StatusCode::BAD_REQUEST, "Unknown plugin source.").into());
        }

        // replacing removes an existing JAR, so install alone is not enough
        if data.replace_filename.is_some() {
            permissions.has_server_permission("plugins.update")?;
        }

        let settings = crate::service::load_settings(&state).await?;
        let http = build_http_client()?;
        let detection = crate::service::get_server_config_dto(&state, &server.0, false).await?;

        let details = get_project_details(&http, &settings, source, &data.project_id).await?;
        let versions = get_project_versions(
            &http,
            &settings,
            source,
            &data.project_id,
            detection.effective_platform.as_deref(),
            detection.effective_mc_version.as_deref(),
        )
        .await?;

        let selected = match &data.version_id {
            Some(vid) if !vid.trim().is_empty() => versions
                .iter()
                .find(|v| v.id == vid.trim())
                .ok_or_else(|| {
                    http_err(StatusCode::NOT_FOUND, "Requested plugin version not found.")
                })?,
            _ => pick_best_compatible_version(&versions).ok_or_else(|| {
                http_err(
                    StatusCode::CONFLICT,
                    "No automatically compatible version was found for this server. Open the version selector to pick a version manually.",
                )
            })?,
        };

        if selected.external_only {
            return Err(http_err(
                StatusCode::BAD_REQUEST,
                "This plugin restricts direct downloads. Please download it manually from its source page.",
            )
            .into());
        }

        let Some(dl_url) = selected.download_url.clone() else {
            return Err(http_err(
                StatusCode::BAD_REQUEST,
                "Selected plugin version has no download URL.",
            )
            .into());
        };

        let action = if data.replace_filename.is_some() {
            "update"
        } else {
            "install"
        };
        let installed = download_and_install_plugin(
            &state,
            &server.0,
            &settings,
            InstallRequest {
                source,
                project_id: Some(details.summary.id.clone()),
                project_slug: Some(details.summary.slug.clone()),
                project_name: details.summary.name.clone(),
                project_url: Some(details.summary.project_url.clone()),
                icon_url: details.summary.icon_url.clone(),
                version_id: Some(selected.id.clone()),
                version_number: Some(selected.version_number.clone()),
                download_url: dl_url,
                filename: selected.filename.clone(),
                replace_filename: data.replace_filename.clone(),
                action,
                actor_uuid: user.uuid,
                allow_any_https: false,
            },
        )
        .await?;

        let mut installed_dependencies = Vec::new();
        for dep in data.dependencies.into_iter().take(10) {
            let dep_src = PluginSource::from_str(&dep.source).unwrap_or(PluginSource::Unknown);
            if dep_src == PluginSource::Unknown {
                continue;
            }
            let Ok(dep_details) =
                get_project_details(&http, &settings, dep_src, &dep.project_id).await
            else {
                continue;
            };
            let Ok(dep_versions) = get_project_versions(
                &http,
                &settings,
                dep_src,
                &dep.project_id,
                detection.effective_platform.as_deref(),
                detection.effective_mc_version.as_deref(),
            )
            .await
            else {
                continue;
            };
            let dep_ver = match &dep.version_id {
                Some(vid) if !vid.trim().is_empty() => dep_versions.iter().find(|v| &v.id == vid),
                _ => pick_best_compatible_version(&dep_versions),
            };
            if let Some(dv) = dep_ver
                && !dv.external_only
                && let Some(dep_url) = dv.download_url.clone()
                && let Ok(dep_res) = download_and_install_plugin(
                    &state,
                    &server.0,
                    &settings,
                    InstallRequest {
                        source: dep_src,
                        project_id: Some(dep_details.summary.id.clone()),
                        project_slug: Some(dep_details.summary.slug.clone()),
                        project_name: dep_details.summary.name.clone(),
                        project_url: Some(dep_details.summary.project_url.clone()),
                        icon_url: dep_details.summary.icon_url.clone(),
                        version_id: Some(dv.id.clone()),
                        version_number: Some(dv.version_number.clone()),
                        download_url: dep_url,
                        filename: dv.filename.clone(),
                        replace_filename: None,
                        action: "install",
                        actor_uuid: user.uuid,
                        allow_any_https: false,
                    },
                )
                .await
            {
                installed_dependencies.push(dep_res.filename);
            }
        }

        activity_logger
            .log(
                if action == "update" {
                    "server:plugin.update"
                } else {
                    "server:plugin.install"
                },
                serde_json::json!({
                    "source": source.as_str(),
                    "project_id": details.summary.id,
                    "project_name": details.summary.name,
                    "version": selected.version_number,
                    "filename": installed.filename,
                    "replaced_filename": installed.replaced_filename,
                    "dependencies": installed_dependencies,
                }),
            )
            .await;

        ApiResponse::new_serialized(Response {
            filename: installed.filename,
            version_number: selected.version_number.clone(),
            project_name: details.summary.name,
            sha256: installed.sha256,
            plugin_meta: installed.plugin_meta,
            installed_dependencies,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod install_url {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{JarPluginMeta, PluginSource},
        security::http_err,
        service::{InstallRequest, download_and_install_plugin},
    };
    use axum::http::StatusCode;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        url: String,
        filename: Option<String>,
        name: Option<String>,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        filename: String,
        project_name: String,
        plugin_meta: JarPluginMeta,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.install")?;
        let settings = crate::service::load_settings(&state).await?;
        if !settings.enable_direct_url {
            return Err(http_err(
                StatusCode::FORBIDDEN,
                "Direct HTTPS URL installs are disabled by the administrator.",
            )
            .into());
        }

        let derived_filename = data
            .filename
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                data.url
                    .split('?')
                    .next()
                    .unwrap_or(&data.url)
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("plugin.jar")
                    .to_string()
            });

        let project_name = data
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| derived_filename.trim_end_matches(".jar").to_string());

        let res = download_and_install_plugin(
            &state,
            &server.0,
            &settings,
            InstallRequest {
                source: PluginSource::Url,
                project_id: None,
                project_slug: None,
                project_name: project_name.clone(),
                project_url: Some(data.url.clone()),
                icon_url: None,
                version_id: None,
                version_number: None,
                download_url: data.url.clone(),
                filename: derived_filename,
                replace_filename: None,
                action: "install",
                actor_uuid: user.uuid,
                allow_any_https: true,
            },
        )
        .await?;

        activity_logger
            .log(
                "server:plugin.install",
                serde_json::json!({
                    "source": "url",
                    "url": data.url,
                    "filename": res.filename,
                }),
            )
            .await;

        ApiResponse::new_serialized(Response {
            filename: res.filename,
            project_name,
            plugin_meta: res.plugin_meta,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod check_updates {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use serde::Serialize;
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct Response {
        updates_found: u64,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        let settings = crate::service::load_settings(&state).await?;
        let detection = crate::service::get_server_config_dto(&state, &server.0, false).await?;
        let updates_found = crate::service::check_updates_for_server_uuid(
            &state,
            &settings,
            server.uuid,
            detection.effective_platform.as_deref(),
            detection.effective_mc_version.as_deref(),
        )
        .await?;

        ApiResponse::new_serialized(Response { updates_found }).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod update {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::PluginSource,
        security::http_err,
        service::{InstallRequest, download_and_install_plugin},
    };
    use axum::http::StatusCode;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use sqlx::Row;
    use std::str::FromStr;
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        filename: String,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        filename: String,
        version_number: Option<String>,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        let settings = crate::service::load_settings(&state).await?;

        let row = sqlx::query(
            r#"
            SELECT source, project_id, project_slug, project_name, project_url, icon_url,
                   latest_version_id, latest_version_number, latest_download_url, latest_filename
            FROM dev_adi_plugin_installer_installed
            WHERE server_uuid = $1 AND filename = $2 AND update_available = TRUE
            "#,
        )
        .bind(server.uuid)
        .bind(&data.filename)
        .fetch_optional(state.database.read())
        .await?
        .ok_or_else(|| http_err(StatusCode::NOT_FOUND, "No pending update for this plugin."))?;

        let source_str: String = row.try_get("source").unwrap_or_default();
        let source = PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown);
        let project_name: String = row.try_get("project_name")?;
        let latest_url: String = row
            .try_get::<Option<String>, _>("latest_download_url")?
            .ok_or_else(|| {
                http_err(
                    StatusCode::BAD_REQUEST,
                    "Update has no direct download URL.",
                )
            })?;
        let latest_filename: String = row
            .try_get::<Option<String>, _>("latest_filename")?
            .unwrap_or_else(|| data.filename.clone());
        let latest_vid: Option<String> = row.try_get("latest_version_id").ok().flatten();
        let latest_vnum: Option<String> = row.try_get("latest_version_number").ok().flatten();

        let res = download_and_install_plugin(
            &state,
            &server.0,
            &settings,
            InstallRequest {
                source,
                project_id: row.try_get("project_id").ok().flatten(),
                project_slug: row.try_get("project_slug").ok().flatten(),
                project_name: project_name.clone(),
                project_url: row.try_get("project_url").ok().flatten(),
                icon_url: row.try_get("icon_url").ok().flatten(),
                version_id: latest_vid,
                version_number: latest_vnum.clone(),
                download_url: latest_url,
                filename: latest_filename,
                replace_filename: Some(data.filename.clone()),
                action: "update",
                actor_uuid: user.uuid,
                allow_any_https: false,
            },
        )
        .await?;

        activity_logger
            .log(
                "server:plugin.update",
                serde_json::json!({
                    "project_name": project_name,
                    "old_filename": data.filename,
                    "new_filename": res.filename,
                    "version": latest_vnum,
                }),
            )
            .await;

        ApiResponse::new_serialized(Response {
            filename: res.filename,
            version_number: latest_vnum,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod update_all {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::PluginSource,
        service::{InstallRequest, download_and_install_plugin},
    };
    use serde::Serialize;
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use sqlx::Row;
    use std::str::FromStr;
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct Response {
        updated: Vec<String>,
        failed: Vec<String>,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        let settings = crate::service::load_settings(&state).await?;

        let rows = sqlx::query(
            r#"
            SELECT filename, source, project_id, project_slug, project_name, project_url, icon_url,
                   latest_version_id, latest_version_number, latest_download_url, latest_filename
            FROM dev_adi_plugin_installer_installed
            WHERE server_uuid = $1 AND update_available = TRUE AND pinned = FALSE AND latest_download_url IS NOT NULL
            "#,
        )
        .bind(server.uuid)
        .fetch_all(state.database.read())
        .await?;

        let mut updated = Vec::new();
        let mut failed = Vec::new();

        for row in rows {
            let filename: String = row.try_get("filename")?;
            let project_name: String = row.try_get("project_name")?;
            let source_str: String = row.try_get("source").unwrap_or_default();
            let source = PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown);
            let Some(url) = row
                .try_get::<Option<String>, _>("latest_download_url")
                .ok()
                .flatten()
            else {
                failed.push(project_name);
                continue;
            };
            let new_filename = row
                .try_get::<Option<String>, _>("latest_filename")
                .ok()
                .flatten()
                .unwrap_or_else(|| filename.clone());

            match download_and_install_plugin(
                &state,
                &server.0,
                &settings,
                InstallRequest {
                    source,
                    project_id: row.try_get("project_id").ok().flatten(),
                    project_slug: row.try_get("project_slug").ok().flatten(),
                    project_name: project_name.clone(),
                    project_url: row.try_get("project_url").ok().flatten(),
                    icon_url: row.try_get("icon_url").ok().flatten(),
                    version_id: row.try_get("latest_version_id").ok().flatten(),
                    version_number: row.try_get("latest_version_number").ok().flatten(),
                    download_url: url,
                    filename: new_filename,
                    replace_filename: Some(filename),
                    action: "update",
                    actor_uuid: user.uuid,
                    allow_any_https: false,
                },
            )
            .await
            {
                Ok(_) => updated.push(project_name),
                Err(err) => {
                    tracing::warn!(plugin = %project_name, error = %err, "bulk plugin update failed");
                    failed.push(project_name);
                }
            }
        }

        activity_logger
            .log(
                "server:plugin.update-all",
                serde_json::json!({
                    "updated": updated,
                    "failed": failed,
                }),
            )
            .await;

        ApiResponse::new_serialized(Response { updated, failed }).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod toggle {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::PluginSource,
        security::validate_existing_filename,
        service::{lock_server, mark_dirty, record_history, set_plugin_enabled},
    };
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        filenames: Vec<String>,
        enabled: bool,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        toggled: usize,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        let wings = server.node.fetch_cached(&state.database).await?.api_client(&state.database).await?;
        let target_dir = crate::service::get_server_config_dto(&state, &server.0, false)
            .await?
            .target_dir;

        // validate everything before changing anything
        let filenames = data
            .filenames
            .iter()
            .take(100)
            .map(|raw| validate_existing_filename(raw))
            .collect::<Result<Vec<_>, _>>()?;

        let _guard = lock_server(server.uuid).await;
        let mut toggled = 0;
        for filename in filenames {
            let Some(new_name) = set_plugin_enabled(
                &state,
                &server.0,
                &wings,
                &target_dir,
                &filename,
                data.enabled,
            )
            .await?
            else {
                continue;
            };
            toggled += 1;
            record_history(
                &state,
                server.uuid,
                if data.enabled { "enable" } else { "disable" },
                PluginSource::Unknown,
                None,
                new_name.trim_end_matches(".disabled").trim_end_matches(".jar"),
                &new_name,
                user.uuid,
            )
            .await;
            mark_dirty(&state, server.uuid, true).await;
        }

        if toggled > 0 {
            activity_logger
                .log(
                    "server:plugin.toggle",
                    serde_json::json!({
                        "enabled": data.enabled,
                        "count": toggled,
                    }),
                )
                .await;
        }

        ApiResponse::new_serialized(Response {
            toggled,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod pin {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        filename: String,
        pinned: bool,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        pinned: bool,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        crate::security::validate_existing_filename(&data.filename)?;
        sqlx::query(
            r#"
            INSERT INTO dev_adi_plugin_installer_installed (server_uuid, filename, project_name, pinned, updated_at)
            VALUES ($1, $2, $3, $4, now())
            ON CONFLICT (server_uuid, filename) DO UPDATE SET
                pinned = EXCLUDED.pinned,
                updated_at = now()
            "#,
        )
        .bind(server.uuid)
        .bind(&data.filename)
        .bind(data.filename.trim_end_matches(".disabled").trim_end_matches(".jar"))
        .bind(data.pinned)
        .execute(state.database.write())
        .await?;

        ApiResponse::new_serialized(Response {
            pinned: data.pinned,
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod remove {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::PluginSource,
        security::{sanitize_config_folder_name, validate_existing_filename},
        service::{ensure_not_ignored, lock_server, mark_dirty, record_history},
    };
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        filenames: Vec<String>,
        #[serde(default)]
        delete_config_folders: Vec<String>,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        removed: usize,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.delete")?;
        let wings = server.node.fetch_cached(&state.database).await?.api_client(&state.database).await?;

        let target_dir = crate::service::get_server_config_dto(&state, &server.0, false)
            .await?
            .target_dir;

        let mut to_delete: Vec<compact_str::CompactString> = Vec::new();
        let mut clean_jars: Vec<String> = Vec::new();

        for raw in data.filenames.into_iter().take(100) {
            let clean = validate_existing_filename(&raw)?;
            ensure_not_ignored(&server.0, &target_dir, &clean, false)?;
            to_delete.push(clean.clone().into());
            clean_jars.push(clean);
        }
        for raw_folder in data.delete_config_folders.into_iter().take(100) {
            if let Some(folder) = sanitize_config_folder_name(&raw_folder) {
                ensure_not_ignored(&server.0, &target_dir, &folder, true)?;
                to_delete.push(folder.into());
            }
        }

        if !to_delete.is_empty() {
            let _guard = lock_server(server.uuid).await;
            wings
                .post_servers_server_files_delete(
                    server.uuid,
                    &wings_api::servers_server_files_delete::post::RequestBody {
                        root: target_dir.as_str().into(),
                        files: to_delete,
                    },
                )
                .await
                .map_err(|e| crate::security::http_err(axum::http::StatusCode::BAD_GATEWAY, format!("Failed deleting plugins: {e:?}")))?;

            for jar in &clean_jars {
                let _ = sqlx::query(
                    "DELETE FROM dev_adi_plugin_installer_installed WHERE server_uuid = $1 AND filename = $2",
                )
                .bind(server.uuid)
                .bind(jar)
                .execute(state.database.write())
                .await;

                record_history(
                    &state,
                    server.uuid,
                    "remove",
                    PluginSource::Unknown,
                    None,
                    jar.trim_end_matches(".disabled").trim_end_matches(".jar"),
                    jar,
                    user.uuid,
                )
                .await;
            }

            mark_dirty(&state, server.uuid, true).await;
            activity_logger
                .log(
                    "server:plugin.delete",
                    serde_json::json!({
                        "files": clean_jars,
                    }),
                )
                .await;
        }

        ApiResponse::new_serialized(Response {
            removed: clean_jars.len(),
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod history {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::models::HistoryEntryDto;
    use axum::extract::Query;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(Deserialize)]
    pub struct Params {
        #[serde(default = "default_limit")]
        limit: i64,
    }

    fn default_limit() -> i64 {
        50
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        entries: Vec<HistoryEntryDto>,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
        Query(params): Query<Params>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let entries = crate::service::list_history(&state, server.uuid, params.limit).await?;
        ApiResponse::new_serialized(Response { entries }).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

mod rollback {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::PluginSource,
        security::http_err,
        service::{InstallRequest, download_and_install_plugin, mark_dirty, restore_backup},
    };
    use axum::http::StatusCode;
    use serde::{Deserialize, Serialize};
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use sqlx::Row;
    use std::str::FromStr;
    use utoipa::ToSchema;
    use uuid::Uuid;

    #[derive(ToSchema, Deserialize)]
    pub struct Payload {
        history_id: Uuid,
    }

    #[derive(ToSchema, Serialize)]
    struct Response {
        restored_filename: String,
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))), request_body = inline(Payload))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(data): shared::Payload<Payload>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.update")?;
        let row = sqlx::query(
            r#"
            SELECT source, project_id, project_name, filename,
                   previous_filename, previous_version_id, previous_version_number,
                   previous_download_url, backup_filename
            FROM dev_adi_plugin_installer_history
            WHERE id = $1 AND server_uuid = $2
            "#,
        )
        .bind(data.history_id)
        .bind(server.uuid)
        .fetch_optional(state.database.read())
        .await?
        .ok_or_else(|| http_err(StatusCode::NOT_FOUND, "History entry not found."))?;

        let current_filename: String = row.try_get("filename")?;
        let project_name: String = row.try_get("project_name")?;
        let source_str: String = row.try_get("source").unwrap_or_default();
        let source = PluginSource::from_str(&source_str).unwrap_or(PluginSource::Unknown);
        let prev_filename: Option<String> = row.try_get("previous_filename").ok().flatten();
        let prev_url: Option<String> = row.try_get("previous_download_url").ok().flatten();
        let prev_vid: Option<String> = row.try_get("previous_version_id").ok().flatten();
        let prev_vnum: Option<String> = row.try_get("previous_version_number").ok().flatten();
        let backup: Option<String> = row.try_get("backup_filename").ok().flatten();
        let target_name = prev_filename.clone().unwrap_or_else(|| current_filename.clone());

        let restored_filename = if let Some(bak) = backup {
            let wings = server.node.fetch_cached(&state.database).await?.api_client(&state.database).await?;
            let target_dir = crate::service::get_server_config_dto(&state, &server.0, false)
                .await?
                .target_dir;
            let undo = restore_backup(
                &server.0,
                &wings,
                &target_dir,
                &bak,
                &current_filename,
                &target_name,
            )
            .await?;

            let _ = sqlx::query(
                r#"
                UPDATE dev_adi_plugin_installer_installed SET
                    filename = $3, enabled = $6, version_id = $4, version_number = $5,
                    download_url = NULL, update_available = FALSE, updated_at = now()
                WHERE server_uuid = $1 AND filename = $2
                "#,
            )
            .bind(server.uuid)
            .bind(&current_filename)
            .bind(&target_name)
            .bind(&prev_vid)
            .bind(&prev_vnum)
            .bind(!target_name.to_ascii_lowercase().ends_with(".disabled"))
            .execute(state.database.write())
            .await;

            let _ = sqlx::query(
                r#"
                INSERT INTO dev_adi_plugin_installer_history (
                    server_uuid, action, source, project_id, project_name, filename,
                    previous_filename, backup_filename, actor_uuid
                )
                VALUES ($1, 'rollback', $2, $3, $4, $5, $6, $7, $8)
                "#,
            )
            .bind(server.uuid)
            .bind(source.as_str())
            .bind(row.try_get::<Option<String>, _>("project_id").ok().flatten())
            .bind(&project_name)
            .bind(&target_name)
            .bind(&current_filename)
            .bind(&undo)
            .bind(user.uuid)
            .execute(state.database.write())
            .await;
            mark_dirty(&state, server.uuid, true).await;
            target_name
        } else if let Some(url) = prev_url {
            let settings = crate::service::load_settings(&state).await?;
            if source == PluginSource::Url && !settings.enable_direct_url {
                return Err(http_err(
                    StatusCode::FORBIDDEN,
                    "Direct HTTPS URL installs are disabled by the administrator.",
                )
                .into());
            }
            let res = download_and_install_plugin(
                &state,
                &server.0,
                &settings,
                InstallRequest {
                    source,
                    project_id: row.try_get("project_id").ok().flatten(),
                    project_slug: None,
                    project_name: project_name.clone(),
                    project_url: None,
                    icon_url: None,
                    version_id: prev_vid,
                    version_number: prev_vnum,
                    download_url: url,
                    filename: target_name,
                    replace_filename: Some(current_filename),
                    action: "rollback",
                    actor_uuid: user.uuid,
                    allow_any_https: source == PluginSource::Url,
                },
            )
            .await?;
            res.filename
        } else {
            return Err(http_err(
                StatusCode::BAD_REQUEST,
                "This history entry has no backup or previous URL to roll back to.",
            )
            .into());
        };

        activity_logger
            .log(
                "server:plugin.rollback",
                serde_json::json!({
                    "project_name": project_name,
                    "restored_filename": restored_filename,
                }),
            )
            .await;

        ApiResponse::new_serialized(Response { restored_filename }).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod manifest {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use crate::{
        models::{PluginManifestDto, PluginManifestEntry, PluginSource},
        providers::{get_project_details, get_project_versions, pick_best_compatible_version},
        security::build_http_client,
        service::{InstallRequest, download_and_install_plugin},
    };
    use chrono::Utc;
    use serde::Serialize;
    use shared::{
        GetState,
        models::{
            server::{GetServer, GetServerActivityLogger},
            user::{GetPermissionManager, GetUser},
        },
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct ImportResponse {
        installed: Vec<String>,
        skipped: Vec<String>,
        failed: Vec<String>,
    }

    #[utoipa::path(get, path = "/", responses((status = OK, body = PluginManifestDto)))]
    pub async fn get_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.read")?;
        let settings = crate::service::load_settings(&state).await?;
        let detection = crate::service::get_server_config_dto(&state, &server.0, false).await?;
        let installed =
            crate::service::list_installed_plugins(&state, &server.0, &settings, false).await?;

        let plugins = installed
            .into_iter()
            .filter_map(|p| {
                let project_id = p.project_id?;
                if p.source == PluginSource::Unknown {
                    return None;
                }
                Some(PluginManifestEntry {
                    source: p.source,
                    project_id,
                    project_name: p.project_name,
                    version_id: p.version_id,
                    version_number: p.version_number,
                    filename: p.filename,
                    enabled: p.enabled,
                })
            })
            .collect();

        ApiResponse::new_serialized(PluginManifestDto {
            format_version: 1,
            exported_at: Utc::now(),
            platform: detection.effective_platform,
            mc_version: detection.effective_mc_version,
            plugins,
        })
        .ok()
    }

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(ImportResponse))), request_body = PluginManifestDto)]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        user: GetUser,
        server: GetServer,
        activity_logger: GetServerActivityLogger,
        shared::Payload(manifest): shared::Payload<PluginManifestDto>,
    ) -> ApiResponseResult {
        permissions.has_server_permission("plugins.install")?;
        let settings = crate::service::load_settings(&state).await?;
        let detection = crate::service::get_server_config_dto(&state, &server.0, false).await?;
        let http = build_http_client()?;

        let mut installed = Vec::new();
        let mut skipped = Vec::new();
        let mut failed = Vec::new();

        for entry in manifest.plugins.into_iter().take(60) {
            if entry.source == PluginSource::Unknown || entry.source == PluginSource::Url {
                skipped.push(entry.project_name);
                continue;
            }
            let Ok(details) =
                get_project_details(&http, &settings, entry.source, &entry.project_id).await
            else {
                failed.push(entry.project_name);
                continue;
            };
            let Ok(versions) = get_project_versions(
                &http,
                &settings,
                entry.source,
                &entry.project_id,
                detection.effective_platform.as_deref(),
                detection.effective_mc_version.as_deref(),
            )
            .await
            else {
                failed.push(entry.project_name);
                continue;
            };
            let chosen = entry
                .version_id
                .as_deref()
                .and_then(|vid| versions.iter().find(|v| v.id == vid && !v.external_only))
                .or_else(|| pick_best_compatible_version(&versions));

            let Some(ver) = chosen else {
                failed.push(entry.project_name);
                continue;
            };
            let Some(url) = ver.download_url.clone() else {
                failed.push(entry.project_name);
                continue;
            };

            match download_and_install_plugin(
                &state,
                &server.0,
                &settings,
                InstallRequest {
                    source: entry.source,
                    project_id: Some(details.summary.id.clone()),
                    project_slug: Some(details.summary.slug.clone()),
                    project_name: details.summary.name.clone(),
                    project_url: Some(details.summary.project_url.clone()),
                    icon_url: details.summary.icon_url.clone(),
                    version_id: Some(ver.id.clone()),
                    version_number: Some(ver.version_number.clone()),
                    download_url: url,
                    filename: ver.filename.clone(),
                    replace_filename: None,
                    action: "install",
                    actor_uuid: user.uuid,
                    allow_any_https: false,
                },
            )
            .await
            {
                Ok(res) => {
                    if !entry.enabled && disable(&state, &server.0, &res.filename).await.is_err() {
                        failed.push(format!("{} (installed, could not disable)", details.summary.name));
                        continue;
                    }
                    installed.push(details.summary.name)
                }
                Err(_) => failed.push(entry.project_name),
            }
        }

        activity_logger
            .log(
                "server:plugin.manifest-import",
                serde_json::json!({
                    "installed": installed.len(),
                    "skipped": skipped.len(),
                    "failed": failed.len(),
                }),
            )
            .await;

        ApiResponse::new_serialized(ImportResponse {
            installed,
            skipped,
            failed,
        })
        .ok()
    }

    async fn disable(
        state: &shared::State,
        server: &shared::models::server::Server,
        filename: &str,
    ) -> Result<(), anyhow::Error> {
        let wings = server
            .node
            .fetch_cached(&state.database)
            .await?
            .api_client(&state.database)
            .await?;
        let target_dir = crate::service::get_server_config_dto(state, server, false)
            .await?
            .target_dir;
        let _guard = crate::service::lock_server(server.uuid).await;
        crate::service::set_plugin_enabled(state, server, &wings, &target_dir, filename, false)
            .await?;
        Ok(())
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

mod clear_dirty {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use serde::Serialize;
    use shared::{
        GetState,
        models::{server::GetServer, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct Response {}

    #[utoipa::path(post, path = "/", responses((status = OK, body = inline(Response))))]
    pub async fn post_route(
        state: GetState,
        permissions: GetPermissionManager,
        server: GetServer,
    ) -> ApiResponseResult {
        permissions
            .has_server_permission("control.restart")
            .or_else(|_| permissions.has_server_permission("plugins.update"))?;
        crate::service::mark_dirty(&state, server.uuid, false).await;
        ApiResponse::new_serialized(Response {}).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(post_route))
            .with_state(state.clone())
    }
}

pub fn router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .nest("/sources", sources::router(state))
        .nest("/detect", detect::router(state))
        .nest("/override", override_cfg::router(state))
        .nest("/search", search::router(state))
        .nest("/game-versions", game_versions::router(state))
        .nest("/project", project::router(state))
        .nest("/versions", versions::router(state))
        .nest("/installed", installed::router(state))
        .nest("/install", install::router(state))
        .nest("/install-url", install_url::router(state))
        .nest("/check-updates", check_updates::router(state))
        .nest("/update", update::router(state))
        .nest("/update-all", update_all::router(state))
        .nest("/toggle", toggle::router(state))
        .nest("/pin", pin::router(state))
        .nest("/remove", remove::router(state))
        .nest("/history", history::router(state))
        .nest("/rollback", rollback::router(state))
        .nest("/manifest", manifest::router(state))
        .nest("/clear-dirty", clear_dirty::router(state))
        .with_state(state.clone())
}
