mod detector;
mod jar_parser;
mod models;
mod providers;
mod routes;
mod security;
mod service;
mod settings;

use indexmap::IndexMap;
use shared::{
    State,
    extensions::{
        Extension, ExtensionPermissionsBuilder, ExtensionRouteBuilder,
        background_tasks::BackgroundTaskBuilder,
        index_html::{CspDirective, IndexHtmlBuilder},
        settings::ExtensionSettingsDeserializer,
    },
    permissions::PermissionGroup,
};
use std::{str::FromStr, sync::Arc};

const RELEASE_URL: &str =
    "https://api.github.com/repos/Aditya-bit26/Plugin-Installer-Extension-Calagopus-/releases/latest";

#[derive(serde::Deserialize, serde::Serialize)]
struct LatestRelease {
    tag_name: String,
    body: Option<String>,
}

#[derive(Default)]
pub struct ExtensionStruct;

#[async_trait::async_trait]
impl Extension for ExtensionStruct {
    async fn initialize(&mut self, _state: State) {
        tracing::info!("dev.adi.plugininstaller extension initialized");
    }

    async fn check_for_updates(
        &self,
        state: State,
        current_version: &semver::Version,
    ) -> Result<Option<shared::extensions::ExtensionUpdateInfo>, anyhow::Error> {
        let release: LatestRelease = state
            .cache
            .cached("dev.adi.plugininstaller::latest-release", 60 * 60, || async {
                state
                    .client
                    .get(RELEASE_URL)
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<LatestRelease>()
                    .await
            })
            .await?;

        let latest = semver::Version::parse(release.tag_name.trim_start_matches('v'))?;
        if latest <= *current_version {
            return Ok(None);
        }

        let changes: Vec<compact_str::CompactString> = release
            .body
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(compact_str::CompactString::from)
            .collect();

        Ok(Some(shared::extensions::ExtensionUpdateInfo {
            version: latest,
            changes,
        }))
    }

    async fn initialize_router(
        &mut self,
        state: State,
        builder: ExtensionRouteBuilder,
    ) -> ExtensionRouteBuilder {
        builder
            .add_admin_api_router(|routes| {
                routes.nest(
                    "/extensions/dev.adi.plugininstaller",
                    routes::admin::router(&state),
                )
            })
            .add_client_server_api_router(|routes| {
                routes.nest("/plugins", routes::server::router(&state))
            })
    }

    async fn initialize_permissions(
        &mut self,
        _state: State,
        builder: ExtensionPermissionsBuilder,
    ) -> ExtensionPermissionsBuilder {
        builder.add_server_permission_group(
            "plugins",
            PermissionGroup {
                description: "Permissions for browsing, installing, updating, and managing Minecraft plugins.",
                permissions: IndexMap::from([
                    (
                        "read",
                        "Allows browsing plugin sources, viewing installed plugins, checking updates, and viewing history.",
                    ),
                    (
                        "install",
                        "Allows installing new plugins, importing plugin manifests, and installing from direct HTTPS URLs.",
                    ),
                    (
                        "update",
                        "Allows updating plugins, switching versions, enabling/disabling, pinning, rolling back, and overriding server detection.",
                    ),
                    (
                        "delete",
                        "Allows deleting installed plugin JARs and their configuration folders.",
                    ),
                ]),
            },
        )
    }

    async fn initialize_background_tasks(
        &mut self,
        _state: State,
        builder: BackgroundTaskBuilder,
    ) -> BackgroundTaskBuilder {
        if let Ok(cron) = croner::Cron::from_str("0 0 * * * *") {
            builder
                .add_cron_task(
                    "dev_adi_plugin_installer_update_check",
                    cron,
                    service::run_background_update_check,
                )
                .await;
        }
        builder
    }

    async fn initialize_index_html(
        &mut self,
        _state: State,
        builder: IndexHtmlBuilder,
    ) -> IndexHtmlBuilder {
        builder
            .add_csp_source(CspDirective::ImgSrc, "https://cdn.modrinth.com")
            .add_csp_source(CspDirective::ImgSrc, "https://media.forgecdn.net")
            .add_csp_source(CspDirective::ImgSrc, "https://hangarcdn.papermc.io")
            .add_csp_source(CspDirective::ImgSrc, "https://www.spigotmc.org")
            .add_csp_source(CspDirective::ImgSrc, "https://raw.githubusercontent.com");
        builder
    }

    async fn settings_deserializer(&self, _state: State) -> ExtensionSettingsDeserializer {
        Arc::new(settings::ExtensionSettingsDataDeserializer)
    }
}
