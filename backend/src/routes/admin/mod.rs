use shared::State;
use utoipa_axum::router::OpenApiRouter;

mod settings {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use axum::http::StatusCode;
    use compact_str::CompactString;
    use garde::Validate;
    use serde::{Deserialize, Serialize};
    use shared::{
        ApiError, GetState,
        models::{admin_activity::GetAdminActivityLogger, user::GetPermissionManager},
        response::{ApiResponse, ApiResponseResult},
    };
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    pub struct SettingsResponse {
        curseforge_api_key_set: bool,
        enable_modrinth: bool,
        enable_curseforge: bool,
        enable_hangar: bool,
        enable_spigot: bool,
        enable_direct_url: bool,
        max_download_size_mb: u64,
        background_update_checks: bool,
        backup_before_update: bool,
        allowed_extra_hosts: Vec<CompactString>,
    }

    #[derive(ToSchema, Validate, Deserialize)]
    pub struct UpdateSettingsPayload {
        #[garde(skip)]
        curseforge_api_key: Option<CompactString>,
        #[garde(skip)]
        clear_curseforge_api_key: Option<bool>,
        #[garde(skip)]
        enable_modrinth: Option<bool>,
        #[garde(skip)]
        enable_curseforge: Option<bool>,
        #[garde(skip)]
        enable_hangar: Option<bool>,
        #[garde(skip)]
        enable_spigot: Option<bool>,
        #[garde(skip)]
        enable_direct_url: Option<bool>,
        #[garde(range(min = 5, max = 512))]
        max_download_size_mb: Option<u64>,
        #[garde(skip)]
        background_update_checks: Option<bool>,
        #[garde(skip)]
        backup_before_update: Option<bool>,
        #[garde(skip)]
        allowed_extra_hosts: Option<Vec<CompactString>>,
    }

    fn to_response(s: &crate::settings::ExtensionSettingsData) -> SettingsResponse {
        SettingsResponse {
            curseforge_api_key_set: !s.curseforge_api_key.trim().is_empty(),
            enable_modrinth: s.enable_modrinth,
            enable_curseforge: s.enable_curseforge,
            enable_hangar: s.enable_hangar,
            enable_spigot: s.enable_spigot,
            enable_direct_url: s.enable_direct_url,
            max_download_size_mb: s.max_download_size_mb,
            background_update_checks: s.background_update_checks,
            backup_before_update: s.backup_before_update,
            allowed_extra_hosts: s.allowed_extra_hosts.clone(),
        }
    }

    #[utoipa::path(get, path = "/", responses(
        (status = OK, body = inline(SettingsResponse)),
    ))]
    pub async fn get_route(state: GetState, permissions: GetPermissionManager) -> ApiResponseResult {
        permissions.has_admin_permission("settings.read")?;
        let s = crate::service::load_settings(&state).await?;
        ApiResponse::new_serialized(to_response(&s)).ok()
    }

    #[utoipa::path(put, path = "/", responses(
        (status = OK, body = inline(SettingsResponse)),
        (status = BAD_REQUEST, body = ApiError),
    ), request_body = inline(UpdateSettingsPayload))]
    pub async fn put_route(
        state: GetState,
        permissions: GetPermissionManager,
        activity_logger: GetAdminActivityLogger,
        shared::Payload(data): shared::Payload<UpdateSettingsPayload>,
    ) -> ApiResponseResult {
        if let Err(errors) = shared::utils::validate_data(&data) {
            return ApiResponse::new_serialized(ApiError::new_strings_value(errors))
                .with_status(StatusCode::BAD_REQUEST)
                .ok();
        }
        permissions.has_admin_permission("extensions.manage")?;

        let mut settings = state.settings.get_mut().await?;
        let ext: &mut crate::settings::ExtensionSettingsData =
            settings.find_mut_extension_settings()?;

        if data.clear_curseforge_api_key == Some(true) {
            ext.curseforge_api_key = CompactString::default();
        } else if let Some(key) = data.curseforge_api_key {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                ext.curseforge_api_key = trimmed.into();
            }
        }

        if let Some(v) = data.enable_modrinth {
            ext.enable_modrinth = v;
        }
        if let Some(v) = data.enable_curseforge {
            ext.enable_curseforge = v;
        }
        if let Some(v) = data.enable_hangar {
            ext.enable_hangar = v;
        }
        if let Some(v) = data.enable_spigot {
            ext.enable_spigot = v;
        }
        if let Some(v) = data.enable_direct_url {
            ext.enable_direct_url = v;
        }
        if let Some(v) = data.max_download_size_mb {
            ext.max_download_size_mb = v.clamp(5, 512);
        }
        if let Some(v) = data.background_update_checks {
            ext.background_update_checks = v;
        }
        if let Some(v) = data.backup_before_update {
            ext.backup_before_update = v;
        }
        if let Some(hosts) = data.allowed_extra_hosts {
            ext.allowed_extra_hosts = hosts
                .into_iter()
                .map(|h| h.trim().to_ascii_lowercase().into())
                .filter(|h: &CompactString| !h.is_empty())
                .collect();
        }

        let response = to_response(ext);
        settings.save().await?;

        activity_logger
            .log(
                "settings:extensions:update",
                serde_json::json!({
                    "extension": "dev.adi.plugininstaller",
                    "enable_modrinth": response.enable_modrinth,
                    "enable_curseforge": response.enable_curseforge,
                    "enable_hangar": response.enable_hangar,
                    "enable_spigot": response.enable_spigot,
                    "enable_direct_url": response.enable_direct_url,
                    "max_download_size_mb": response.max_download_size_mb,
                    "background_update_checks": response.background_update_checks,
                    "backup_before_update": response.backup_before_update,
                }),
            )
            .await;

        ApiResponse::new_serialized(response).ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .routes(routes!(put_route))
            .with_state(state.clone())
    }
}

mod status {
    use super::State;
    use utoipa_axum::{router::OpenApiRouter, routes};
    use serde::Serialize;
    use shared::{
        GetState,
        models::user::GetPermissionManager,
        response::{ApiResponse, ApiResponseResult},
    };
    use sqlx::Row;
    use utoipa::ToSchema;

    #[derive(ToSchema, Serialize)]
    struct StatusResponse {
        tracked_plugins: i64,
        managed_servers: i64,
        pending_updates: i64,
        enabled_sources: Vec<&'static str>,
        curseforge_configured: bool,
    }

    #[utoipa::path(get, path = "/", responses(
        (status = OK, body = inline(StatusResponse)),
    ))]
    pub async fn get_route(state: GetState, permissions: GetPermissionManager) -> ApiResponseResult {
        permissions.has_admin_permission("settings.read")?;
        let s = crate::service::load_settings(&state).await?;

        let tracked_plugins: i64 = sqlx::query(
            "SELECT COUNT(*)::bigint AS cnt FROM dev_adi_plugin_installer_installed",
        )
        .fetch_one(state.database.read())
        .await?
        .try_get("cnt")
        .unwrap_or(0);

        let managed_servers: i64 = sqlx::query(
            "SELECT COUNT(*)::bigint AS cnt FROM dev_adi_plugin_installer_server_config",
        )
        .fetch_one(state.database.read())
        .await?
        .try_get("cnt")
        .unwrap_or(0);

        let pending_updates: i64 = sqlx::query(
            "SELECT COUNT(*)::bigint AS cnt FROM dev_adi_plugin_installer_installed WHERE update_available = TRUE AND pinned = FALSE",
        )
        .fetch_one(state.database.read())
        .await?
        .try_get("cnt")
        .unwrap_or(0);

        let mut enabled_sources = Vec::new();
        if s.enable_modrinth {
            enabled_sources.push("modrinth");
        }
        if s.is_curseforge_available() {
            enabled_sources.push("curseforge");
        }
        if s.enable_hangar {
            enabled_sources.push("hangar");
        }
        if s.enable_spigot {
            enabled_sources.push("spigot");
        }
        if s.enable_direct_url {
            enabled_sources.push("url");
        }

        ApiResponse::new_serialized(StatusResponse {
            tracked_plugins,
            managed_servers,
            pending_updates,
            enabled_sources,
            curseforge_configured: !s.curseforge_api_key.trim().is_empty(),
        })
        .ok()
    }

    pub fn router(state: &State) -> OpenApiRouter<State> {
        OpenApiRouter::new()
            .routes(routes!(get_route))
            .with_state(state.clone())
    }
}

pub fn router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .nest("/settings", settings::router(state))
        .nest("/status", status::router(state))
        .with_state(state.clone())
}
