pub mod curseforge;
pub mod hangar;
pub mod modrinth;
pub mod spiget;

use crate::{
    models::{
        PluginDetails, PluginSource, PluginSummary, PluginVersion, ReleaseChannel, SearchPageResult,
        SearchQuery, SourceErrorDto,
    },
    settings::ExtensionSettingsData,
};
use anyhow::anyhow;
use axum::http::StatusCode;
use crate::security::http_err;
use std::collections::HashMap;

pub async fn search_plugins(
    client: &reqwest::Client,
    settings: &ExtensionSettingsData,
    source: Option<PluginSource>,
    query: &SearchQuery,
) -> SearchPageResult {
    let sources: Vec<PluginSource> = match source {
        Some(s) => vec![s],
        None => {
            let mut list = Vec::new();
            if settings.enable_modrinth {
                list.push(PluginSource::Modrinth);
            }
            if settings.enable_hangar {
                list.push(PluginSource::Hangar);
            }
            if settings.enable_spigot {
                list.push(PluginSource::Spigot);
            }
            if settings.is_curseforge_available() {
                list.push(PluginSource::Curseforge);
            }
            list
        }
    };

    let per_source_limit = if sources.len() > 1 {
        (query.limit / sources.len() as u32).max(6).min(20)
    } else {
        query.limit.clamp(1, 50)
    };

    let mut per_source_query = query.clone();
    per_source_query.limit = per_source_limit;

    let futures = sources.into_iter().map(|src| {
        let q = per_source_query.clone();
        let cf_key = settings.curseforge_api_key.clone();
        let enabled = match src {
            PluginSource::Modrinth => settings.enable_modrinth,
            PluginSource::Curseforge => settings.is_curseforge_available(),
            PluginSource::Hangar => settings.enable_hangar,
            PluginSource::Spigot => settings.enable_spigot,
            _ => false,
        };
        async move {
            if !enabled {
                let msg = if src == PluginSource::Curseforge {
                    "CurseForge is disabled or missing an API key in Admin > Extensions > Plugin Installer."
                } else {
                    "This source is disabled by the administrator."
                };
                return (
                    src,
                    Err(http_err(StatusCode::BAD_REQUEST, msg)),
                );
            }
            let res = match src {
                PluginSource::Modrinth => modrinth::search(client, &q).await,
                PluginSource::Curseforge => curseforge::search(client, &cf_key, &q).await,
                PluginSource::Hangar => hangar::search(client, &q).await,
                PluginSource::Spigot => spiget::search(client, &q).await,
                _ => Ok((Vec::new(), 0)),
            };
            (src, res)
        }
    });

    let results = futures_util::future::join_all(futures).await;
    let mut items: Vec<PluginSummary> = Vec::new();
    let mut total: u64 = 0;
    let mut source_errors: Vec<SourceErrorDto> = Vec::new();

    for (src, res) in results {
        match res {
            Ok((src_items, src_total)) => {
                total = total.saturating_add(src_total);
                items.extend(src_items);
            }
            Err(err) => {
                tracing::warn!(source = src.as_str(), error = %err, "plugin search source failed");
                source_errors.push(SourceErrorDto {
                    source: src,
                    message: err.to_string(),
                });
            }
        }
    }

    if source.is_none() && query.sort == "downloads" {
        items.sort_by(|a, b| b.downloads.cmp(&a.downloads));
    } else if source.is_none() && query.sort == "updated" {
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    }

    SearchPageResult {
        items,
        total,
        source_errors,
    }
}

pub async fn get_project_details(
    client: &reqwest::Client,
    settings: &ExtensionSettingsData,
    source: PluginSource,
    project_id: &str,
) -> Result<PluginDetails, anyhow::Error> {
    match source {
        PluginSource::Modrinth => {
            if !settings.enable_modrinth {
                return Err(http_err(StatusCode::FORBIDDEN, "Modrinth is disabled."));
            }
            modrinth::get_project(client, project_id).await
        }
        PluginSource::Curseforge => {
            if !settings.is_curseforge_available() {
                return Err(http_err(
                    StatusCode::FORBIDDEN,
                    "CurseForge is disabled or no API key is configured.",
                ));
            }
            curseforge::get_project(client, &settings.curseforge_api_key, project_id).await
        }
        PluginSource::Hangar => {
            if !settings.enable_hangar {
                return Err(http_err(StatusCode::FORBIDDEN, "Hangar is disabled."));
            }
            hangar::get_project(client, project_id).await
        }
        PluginSource::Spigot => {
            if !settings.enable_spigot {
                return Err(http_err(StatusCode::FORBIDDEN, "SpigotMC is disabled."));
            }
            spiget::get_project(client, project_id).await
        }
        _ => Err(http_err(
            StatusCode::BAD_REQUEST,
            "Unsupported plugin source.",
        )),
    }
}

pub async fn get_project_versions(
    client: &reqwest::Client,
    settings: &ExtensionSettingsData,
    source: PluginSource,
    project_id: &str,
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<Vec<PluginVersion>, anyhow::Error> {
    match source {
        PluginSource::Modrinth => {
            if !settings.enable_modrinth {
                return Err(http_err(StatusCode::FORBIDDEN, "Modrinth is disabled."));
            }
            modrinth::get_versions(client, project_id, platform, mc_version).await
        }
        PluginSource::Curseforge => {
            if !settings.is_curseforge_available() {
                return Err(http_err(
                    StatusCode::FORBIDDEN,
                    "CurseForge is disabled or no API key is configured.",
                ));
            }
            curseforge::get_versions(
                client,
                &settings.curseforge_api_key,
                project_id,
                platform,
                mc_version,
            )
            .await
        }
        PluginSource::Hangar => {
            if !settings.enable_hangar {
                return Err(http_err(StatusCode::FORBIDDEN, "Hangar is disabled."));
            }
            hangar::get_versions(client, project_id, platform, mc_version).await
        }
        PluginSource::Spigot => {
            if !settings.enable_spigot {
                return Err(http_err(StatusCode::FORBIDDEN, "SpigotMC is disabled."));
            }
            spiget::get_versions(client, project_id, platform, mc_version).await
        }
        _ => Err(http_err(
            StatusCode::BAD_REQUEST,
            "Unsupported plugin source.",
        )),
    }
}

/// Picks the best compatible version: prefers stable Release -> Beta -> Alpha among compatible versions with a direct download URL.
pub fn pick_best_compatible_version(versions: &[PluginVersion]) -> Option<&PluginVersion> {
    let pick = |channel: ReleaseChannel| {
        versions.iter().find(|v| {
            v.compatible && !v.external_only && v.download_url.is_some() && v.channel == channel
        })
    };

    pick(ReleaseChannel::Release)
        .or_else(|| pick(ReleaseChannel::Beta))
        .or_else(|| pick(ReleaseChannel::Alpha))
}

#[derive(Debug, Clone)]
pub struct HashMatch {
    pub source: PluginSource,
    pub project_id: String,
    pub project_slug: String,
    pub project_name: String,
    pub project_url: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version_number: String,
    pub latest_version_id: Option<String>,
    pub latest_version_number: Option<String>,
    pub latest_download_url: Option<String>,
    pub latest_filename: Option<String>,
    pub latest_changelog: Option<String>,
}

pub async fn identify_by_hashes(
    client: &reqwest::Client,
    settings: &ExtensionSettingsData,
    sha1s: &[String],
    sha256s: &[String],
    cf_fingerprints: &[u32],
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> HashMap<String, HashMatch> {
    let mut matches: HashMap<String, HashMatch> = HashMap::new();

    if settings.enable_modrinth && !sha1s.is_empty() {
        match modrinth::lookup_by_sha1(client, sha1s, platform, mc_version).await {
            Ok(found) => {
                for (hash, m) in found {
                    matches.insert(hash, m);
                }
            }
            Err(err) => tracing::debug!(error = %err, "modrinth hash lookup failed"),
        }
    }

    if settings.enable_hangar && !sha256s.is_empty() {
        match hangar::lookup_by_sha256(client, sha256s).await {
            Ok(found) => {
                for (hash, m) in found {
                    matches.entry(hash).or_insert(m);
                }
            }
            Err(err) => tracing::debug!(error = %err, "hangar hash lookup failed"),
        }
    }

    if settings.is_curseforge_available() && !cf_fingerprints.is_empty() {
        match curseforge::lookup_by_fingerprints(
            client,
            &settings.curseforge_api_key,
            cf_fingerprints,
        )
        .await
        {
            Ok(found) => {
                for (fp, m) in found {
                    matches.entry(fp.to_string()).or_insert(m);
                }
            }
            Err(err) => tracing::debug!(error = %err, "curseforge fingerprint lookup failed"),
        }
    }

    matches
}

#[allow(dead_code)]
pub fn err_context(source: PluginSource, msg: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("{}: {msg}", source.as_str())
}
