use crate::{
    detector::{loader_compatible, version_compatible},
    models::{
        PluginDependency, PluginDetails, PluginSource, PluginSummary, PluginVersion,
        ReleaseChannel, SearchQuery,
    },
    providers::HashMatch,
    security::http_err,
};
use axum::http::StatusCode;
use serde::Deserialize;
use std::collections::HashMap;

const API_BASE: &str = "https://hangar.papermc.io/api/v1";

#[derive(Deserialize)]
struct SearchResponse {
    result: Vec<HangarProject>,
    pagination: HangarPagination,
}

#[derive(Deserialize)]
struct HangarPagination {
    count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HangarProject {
    name: String,
    namespace: HangarNamespace,
    stats: HangarStats,
    category: Option<String>,
    last_updated: Option<String>,
    description: Option<String>,
    avatar_url: Option<String>,
    settings: Option<HangarSettings>,
}

#[derive(Deserialize)]
struct HangarNamespace {
    owner: String,
    slug: String,
}

#[derive(Deserialize)]
struct HangarStats {
    downloads: u64,
}

#[derive(Deserialize)]
struct HangarSettings {
    homepage: Option<String>,
    issues: Option<String>,
    source: Option<String>,
    license: Option<HangarLicense>,
    links: Option<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct HangarLicense {
    name: Option<String>,
}

#[derive(Deserialize)]
struct VersionsResponse {
    result: Vec<HangarVersion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HangarVersion {
    id: u64,
    name: String,
    description: Option<String>,
    created_at: Option<String>,
    channel: HangarChannel,
    downloads: HashMap<String, HangarPlatformDownload>,
    platform_dependencies: Option<HashMap<String, Vec<String>>>,
    plugin_dependencies: Option<HashMap<String, Vec<HangarPluginDep>>>,
}

#[derive(Deserialize)]
struct HangarChannel {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HangarPlatformDownload {
    file_info: Option<HangarFileInfo>,
    external_url: Option<String>,
    download_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HangarFileInfo {
    name: String,
    size_bytes: u64,
    sha256_hash: String,
}

#[derive(Deserialize)]
struct HangarPluginDep {
    name: String,
    required: bool,
    namespace: Option<HangarNamespace>,
}

fn hangar_platform_key(platform: Option<&str>) -> Option<&'static str> {
    match platform.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("velocity") => Some("VELOCITY"),
        Some("waterfall") => Some("WATERFALL"),
        Some("bungeecord") => Some("WATERFALL"),
        Some("paper" | "purpur" | "pufferfish" | "leaves" | "folia" | "spigot" | "bukkit") => {
            Some("PAPER")
        }
        _ => None,
    }
}

fn project_to_summary(p: HangarProject) -> PluginSummary {
    let id = format!("{}/{}", p.namespace.owner, p.namespace.slug);
    let project_url = format!("https://hangar.papermc.io/{id}");
    PluginSummary {
        source: PluginSource::Hangar,
        id: id.clone(),
        slug: p.namespace.slug,
        name: p.name,
        summary: p.description.unwrap_or_default(),
        author: p.namespace.owner,
        icon_url: p.avatar_url,
        project_url,
        downloads: p.stats.downloads,
        updated_at: p.last_updated,
        categories: p.category.into_iter().collect(),
        supported_platforms: vec!["paper".into(), "velocity".into(), "waterfall".into()],
        game_versions: Vec::new(),
        is_external: false,
        is_premium: false,
        price: None,
    }
}

pub async fn search(
    client: &reqwest::Client,
    query: &SearchQuery,
) -> Result<(Vec<PluginSummary>, u64), anyhow::Error> {
    let has_query = !query.query.trim().is_empty();
    let sort = match query.sort.as_str() {
        "downloads" => "-downloads",
        "updated" => "-updated",
        "newest" => "-newest",
        _ if has_query => "-relevance",
        _ => "-downloads",
    };

    let mut base_params = vec![
        ("limit", query.limit.clamp(1, 25).to_string()),
        ("offset", query.offset.to_string()),
        ("sort", sort.to_string()),
    ];

    if has_query {
        base_params.push(("q", query.query.trim().to_string()));
    }
    if let Some(p) = hangar_platform_key(query.platform.as_deref()) {
        base_params.push(("platform", p.to_string()));
    }

    let mc_ver = query
        .mc_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut resp = if let Some(ver) = mc_ver {
        let mut params_with_ver = base_params.clone();
        params_with_ver.push(("version", ver.to_string()));
        client
            .get(format!("{API_BASE}/projects"))
            .query(&params_with_ver)
            .send()
            .await?
    } else {
        client
            .get(format!("{API_BASE}/projects"))
            .query(&base_params)
            .send()
            .await?
    };

    // Hangar strictly validates the `version` query param and returns 400 for newer/CalVer versions (e.g. 26.4.1).
    // Retry without `version` so the platform search still succeeds cleanly.
    if resp.status() == StatusCode::BAD_REQUEST && mc_ver.is_some() {
        tracing::debug!(
            version = mc_ver,
            "hangar rejected version filter with 400; retrying without version"
        );
        resp = client
            .get(format!("{API_BASE}/projects"))
            .query(&base_params)
            .send()
            .await?;
    }

    let resp = resp.error_for_status()?.json::<SearchResponse>().await?;

    let items = resp.result.into_iter().map(project_to_summary).collect();
    Ok((items, resp.pagination.count))
}

pub async fn get_project(
    client: &reqwest::Client,
    project_id: &str,
) -> Result<PluginDetails, anyhow::Error> {
    let slug = project_id
        .rsplit('/')
        .next()
        .unwrap_or(project_id)
        .trim();
    let encoded = urlencoding::encode(slug);

    let resp = client
        .get(format!("{API_BASE}/projects/{encoded}"))
        .send()
        .await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(StatusCode::NOT_FOUND, "Hangar plugin not found."));
    }
    let p = resp.error_for_status()?.json::<HangarProject>().await?;

    let main_page = client
        .get(format!("{API_BASE}/projects/{encoded}/pages/main"))
        .send()
        .await
        .ok()
        .filter(|r| r.status().is_success());

    let body = match main_page {
        Some(r) => r.text().await.unwrap_or_default(),
        None => p.description.clone().unwrap_or_default(),
    };

    let settings = p.settings.as_ref();
    let license = settings.and_then(|s| s.license.as_ref().and_then(|l| l.name.clone()));
    let source_url = settings.and_then(|s| s.source.clone());
    let wiki_url = settings.and_then(|s| s.homepage.clone());
    let issues_url = settings.and_then(|s| s.issues.clone());
    let _ = settings.and_then(|s| s.links.as_ref());

    Ok(PluginDetails {
        summary: project_to_summary(p),
        body,
        body_is_html: false,
        license,
        source_url,
        wiki_url,
        issues_url,
    })
}

pub async fn get_versions(
    client: &reqwest::Client,
    project_id: &str,
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<Vec<PluginVersion>, anyhow::Error> {
    let slug = project_id
        .rsplit('/')
        .next()
        .unwrap_or(project_id)
        .trim();
    let resp = client
        .get(format!(
            "{API_BASE}/projects/{}/versions",
            urlencoding::encode(slug)
        ))
        .query(&[("limit", "25")])
        .send()
        .await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(StatusCode::NOT_FOUND, "Hangar plugin not found."));
    }
    let versions = resp
        .error_for_status()?
        .json::<VersionsResponse>()
        .await?
        .result;

    let preferred_key = hangar_platform_key(platform).unwrap_or("PAPER");

    Ok(versions
        .into_iter()
        .filter_map(|v| {
            let (selected_platform, dl) = v
                .downloads
                .get(preferred_key)
                .map(|d| (preferred_key.to_string(), d))
                .or_else(|| {
                    v.downloads
                        .iter()
                        .next()
                        .map(|(k, d)| (k.clone(), d))
                })?;

            let loaders: Vec<String> = v
                .downloads
                .keys()
                .map(|k| k.to_ascii_lowercase())
                .collect();

            let game_versions: Vec<String> = v
                .platform_dependencies
                .as_ref()
                .and_then(|m| {
                    m.get(&selected_platform).cloned().or_else(|| {
                        let mut all = Vec::new();
                        for list in m.values() {
                            all.extend(list.clone());
                        }
                        Some(all)
                    })
                })
                .unwrap_or_default();

            let compatible = loader_compatible(platform, &loaders)
                && (game_versions.is_empty() || version_compatible(mc_version, &game_versions));

            let filename = dl
                .file_info
                .as_ref()
                .map(|f| f.name.clone())
                .unwrap_or_else(|| format!("{slug}-{}.jar", v.name));
            let download_url = dl.download_url.clone().or_else(|| dl.external_url.clone());
            let external_only = dl.download_url.is_none() && dl.external_url.is_some();

            let dependencies = v
                .plugin_dependencies
                .as_ref()
                .and_then(|m| m.get(&selected_platform))
                .map(|deps| {
                    deps.iter()
                        .map(|d| PluginDependency {
                            source: PluginSource::Hangar,
                            project_id: d
                                .namespace
                                .as_ref()
                                .map(|n| format!("{}/{}", n.owner, n.slug))
                                .unwrap_or_else(|| d.name.clone()),
                            version_id: None,
                            dependency_type: if d.required {
                                "required".to_string()
                            } else {
                                "optional".to_string()
                            },
                            name: Some(d.name.clone()),
                        })
                        .collect()
                })
                .unwrap_or_default();

            Some(PluginVersion {
                id: v.id.to_string(),
                name: v.name.clone(),
                version_number: v.name,
                channel: ReleaseChannel::from_label(&v.channel.name),
                changelog: v.description,
                date_published: v.created_at,
                game_versions,
                loaders,
                filename,
                download_url,
                file_size: dl.file_info.as_ref().map(|f| f.size_bytes),
                sha1: None,
                sha256: dl.file_info.as_ref().map(|f| f.sha256_hash.clone()),
                sha512: None,
                dependencies,
                compatible,
                external_only,
            })
        })
        .collect())
}

pub async fn lookup_by_sha256(
    client: &reqwest::Client,
    sha256s: &[String],
) -> Result<HashMap<String, HashMatch>, anyhow::Error> {
    let mut out = HashMap::new();
    // Hangar supports per-hash lookup via /versions/hash/{hash}; cap batch to avoid rate limits
    for hash in sha256s.iter().take(25) {
        let Ok(resp) = client
            .get(format!("{API_BASE}/versions/hash/{}", urlencoding::encode(hash)))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        let Some(name) = val.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(id) = val.get("id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let project_id = val
            .get("projectId")
            .and_then(|v| v.as_u64())
            .map(|n| n.to_string())
            .unwrap_or_default();

        out.insert(
            hash.clone(),
            HashMatch {
                source: PluginSource::Hangar,
                project_id: project_id.clone(),
                project_slug: project_id,
                project_name: name.to_string(),
                project_url: "https://hangar.papermc.io".to_string(),
                icon_url: None,
                version_id: id.to_string(),
                version_number: name.to_string(),
                latest_version_id: None,
                latest_version_number: None,
                latest_download_url: None,
                latest_filename: None,
                latest_changelog: None,
            },
        );
    }

    Ok(out)
}
