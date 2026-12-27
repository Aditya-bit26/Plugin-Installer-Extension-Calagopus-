use crate::{
    detector::{compatible_loaders, loader_compatible, version_compatible},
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

const API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
    total_hits: u64,
}

#[derive(Deserialize)]
struct SearchHit {
    project_id: String,
    slug: String,
    title: String,
    description: String,
    author: String,
    icon_url: Option<String>,
    downloads: u64,
    date_modified: Option<String>,
    categories: Option<Vec<String>>,
    display_categories: Option<Vec<String>>,
    versions: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct ProjectResponse {
    id: String,
    slug: String,
    title: String,
    description: String,
    body: String,
    icon_url: Option<String>,
    downloads: u64,
    updated: Option<String>,
    categories: Option<Vec<String>>,
    loaders: Option<Vec<String>>,
    game_versions: Option<Vec<String>>,
    license: Option<LicenseInfo>,
    source_url: Option<String>,
    wiki_url: Option<String>,
    issues_url: Option<String>,
    team: Option<String>,
}

#[derive(Deserialize)]
struct LicenseInfo {
    id: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct VersionResponse {
    id: String,
    project_id: String,
    name: String,
    version_number: String,
    version_type: String,
    changelog: Option<String>,
    date_published: Option<String>,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    files: Vec<VersionFile>,
    dependencies: Option<Vec<VersionDependency>>,
}

#[derive(Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    primary: bool,
    size: u64,
    hashes: FileHashes,
}

#[derive(Deserialize)]
struct FileHashes {
    sha1: Option<String>,
    sha512: Option<String>,
}

#[derive(Deserialize)]
struct VersionDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

type VersionCache = parking_lot::Mutex<Option<(std::time::Instant, Vec<String>)>>;
static GAME_VERSIONS: VersionCache = parking_lot::Mutex::new(None);

#[derive(Deserialize)]
struct GameVersionTag {
    version: String,
    version_type: String,
}

/// All Minecraft release versions, newest first. Cached for one hour.
pub async fn game_versions(client: &reqwest::Client) -> Result<Vec<String>, anyhow::Error> {
    if let Some((at, versions)) = GAME_VERSIONS.lock().as_ref()
        && at.elapsed() < std::time::Duration::from_secs(3600)
    {
        return Ok(versions.clone());
    }

    let versions: Vec<String> = client
        .get(format!("{API_BASE}/tag/game_version"))
        .send()
        .await?
        .error_for_status()?
        .json::<Vec<GameVersionTag>>()
        .await?
        .into_iter()
        .filter(|t| t.version_type == "release")
        .map(|t| t.version)
        .collect();

    *GAME_VERSIONS.lock() = Some((std::time::Instant::now(), versions.clone()));
    Ok(versions)
}

pub async fn search(
    client: &reqwest::Client,
    query: &SearchQuery,
) -> Result<(Vec<PluginSummary>, u64), anyhow::Error> {
    let mut facets: Vec<Vec<String>> = vec![vec!["project_type:plugin".to_string()]];

    let loaders = compatible_loaders(query.platform.as_deref());
    if query.platform.is_some() && !loaders.is_empty() {
        facets.push(
            loaders
                .iter()
                .map(|l| format!("categories:{l}"))
                .collect(),
        );
    }
    if let Some(ver) = &query.mc_version
        && !ver.trim().is_empty()
    {
        facets.push(vec![format!("versions:{}", ver.trim())]);
    }
    if let Some(cat) = &query.category
        && !cat.trim().is_empty()
        && cat != "all"
    {
        facets.push(vec![format!("categories:{}", cat.trim())]);
    }

    let index = match query.sort.as_str() {
        "downloads" => "downloads",
        "updated" => "updated",
        "newest" => "newest",
        "follows" => "follows",
        _ => "relevance",
    };

    let facets_json = serde_json::to_string(&facets)?;
    let resp = client
        .get(format!("{API_BASE}/search"))
        .query(&[
            ("query", query.query.as_str()),
            ("facets", facets_json.as_str()),
            ("index", index),
            ("limit", &query.limit.clamp(1, 50).to_string()),
            ("offset", &query.offset.to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json::<SearchResponse>()
        .await?;

    let items = resp
        .hits
        .into_iter()
        .map(|h| {
            let categories = h
                .display_categories
                .or(h.categories)
                .unwrap_or_default();
            let supported_platforms = categories
                .iter()
                .filter(|c| {
                    matches!(
                        c.as_str(),
                        "bukkit"
                            | "spigot"
                            | "paper"
                            | "purpur"
                            | "folia"
                            | "velocity"
                            | "bungeecord"
                            | "waterfall"
                            | "sponge"
                    )
                })
                .cloned()
                .collect();
            PluginSummary {
                source: PluginSource::Modrinth,
                id: h.project_id,
                project_url: format!("https://modrinth.com/plugin/{}", h.slug),
                slug: h.slug,
                name: h.title,
                summary: h.description,
                author: h.author,
                icon_url: h.icon_url,
                downloads: h.downloads,
                updated_at: h.date_modified,
                categories,
                supported_platforms,
                game_versions: h.versions.unwrap_or_default(),
                is_external: false,
                is_premium: false,
                price: None,
            }
        })
        .collect();

    Ok((items, resp.total_hits))
}

pub async fn get_project(
    client: &reqwest::Client,
    project_id: &str,
) -> Result<PluginDetails, anyhow::Error> {
    let url = format!("{API_BASE}/project/{}", urlencoding::encode(project_id));
    let resp = client.get(url).send().await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(StatusCode::NOT_FOUND, "Modrinth plugin not found."));
    }
    let p = resp.error_for_status()?.json::<ProjectResponse>().await?;

    let license = p
        .license
        .and_then(|l| l.name.or(l.id))
        .filter(|s| !s.is_empty());

    Ok(PluginDetails {
        summary: PluginSummary {
            source: PluginSource::Modrinth,
            id: p.id,
            project_url: format!("https://modrinth.com/plugin/{}", p.slug),
            slug: p.slug,
            name: p.title,
            summary: p.description,
            author: p.team.unwrap_or_else(|| "Modrinth".to_string()),
            icon_url: p.icon_url,
            downloads: p.downloads,
            updated_at: p.updated,
            categories: p.categories.unwrap_or_default(),
            supported_platforms: p.loaders.unwrap_or_default(),
            game_versions: p.game_versions.unwrap_or_default(),
            is_external: false,
            is_premium: false,
            price: None,
        },
        body: p.body,
        body_is_html: false,
        license,
        source_url: p.source_url,
        wiki_url: p.wiki_url,
        issues_url: p.issues_url,
    })
}

pub async fn get_versions(
    client: &reqwest::Client,
    project_id: &str,
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<Vec<PluginVersion>, anyhow::Error> {
    let url = format!(
        "{API_BASE}/project/{}/version",
        urlencoding::encode(project_id)
    );
    let resp = client.get(url).send().await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(StatusCode::NOT_FOUND, "Modrinth plugin not found."));
    }
    let versions = resp.error_for_status()?.json::<Vec<VersionResponse>>().await?;

    // Collect required dep IDs for a quick display-name lookup if small
    let mut dep_names: HashMap<String, String> = HashMap::new();
    let req_ids: Vec<String> = versions
        .iter()
        .take(5)
        .flat_map(|v| v.dependencies.iter().flatten())
        .filter(|d| d.dependency_type == "required")
        .filter_map(|d| d.project_id.clone())
        .take(15)
        .collect();

    if !req_ids.is_empty()
        && let Ok(ids_json) = serde_json::to_string(&req_ids)
        && let Ok(r) = client
            .get(format!("{API_BASE}/projects"))
            .query(&[("ids", ids_json)])
            .send()
            .await
        && r.status().is_success()
        && let Ok(projects) = r.json::<Vec<serde_json::Value>>().await
    {
        for p in projects {
            if let (Some(id), Some(title)) = (
                p.get("id").and_then(|v| v.as_str()),
                p.get("title").and_then(|v| v.as_str()),
            ) {
                dep_names.insert(id.to_string(), title.to_string());
            }
        }
    }

    Ok(versions
        .into_iter()
        .filter_map(|v| {
            let file = v
                .files
                .iter()
                .find(|f| f.primary && f.filename.ends_with(".jar"))
                .or_else(|| v.files.iter().find(|f| f.filename.ends_with(".jar")))
                .or_else(|| v.files.iter().find(|f| f.primary))
                .or_else(|| v.files.first())?;

            let compatible = loader_compatible(platform, &v.loaders)
                && version_compatible(mc_version, &v.game_versions);

            let dependencies = v
                .dependencies
                .unwrap_or_default()
                .into_iter()
                .filter_map(|d| {
                    let pid = d.project_id?;
                    Some(PluginDependency {
                        source: PluginSource::Modrinth,
                        name: dep_names.get(&pid).cloned(),
                        project_id: pid,
                        version_id: d.version_id,
                        dependency_type: d.dependency_type,
                    })
                })
                .collect();

            Some(PluginVersion {
                id: v.id,
                name: v.name,
                version_number: v.version_number,
                channel: ReleaseChannel::from_label(&v.version_type),
                changelog: v.changelog,
                date_published: v.date_published,
                game_versions: v.game_versions,
                loaders: v.loaders,
                filename: file.filename.clone(),
                download_url: Some(file.url.clone()),
                file_size: Some(file.size),
                sha1: file.hashes.sha1.clone(),
                sha256: None,
                sha512: file.hashes.sha512.clone(),
                dependencies,
                compatible,
                external_only: false,
            })
        })
        .collect())
}

pub async fn lookup_by_sha1(
    client: &reqwest::Client,
    sha1s: &[String],
    platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<HashMap<String, HashMatch>, anyhow::Error> {
    let body = serde_json::json!({
        "hashes": sha1s,
        "algorithm": "sha1",
    });

    let map = client
        .post(format!("{API_BASE}/version_files"))
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json::<HashMap<String, VersionResponse>>()
        .await?;

    if map.is_empty() {
        return Ok(HashMap::new());
    }

    let project_ids: Vec<String> = map
        .values()
        .map(|v| v.project_id.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();

    let mut project_info: HashMap<String, (String, String, Option<String>)> = HashMap::new();
    if let Ok(ids_json) = serde_json::to_string(&project_ids)
        && let Ok(resp) = client
            .get(format!("{API_BASE}/projects"))
            .query(&[("ids", ids_json)])
            .send()
            .await
        && resp.status().is_success()
        && let Ok(projects) = resp.json::<Vec<serde_json::Value>>().await
    {
        for p in projects {
            if let (Some(id), Some(slug), Some(title)) = (
                p.get("id").and_then(|v| v.as_str()),
                p.get("slug").and_then(|v| v.as_str()),
                p.get("title").and_then(|v| v.as_str()),
            ) {
                let icon = p
                    .get("icon_url")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                project_info.insert(id.to_string(), (slug.to_string(), title.to_string(), icon));
            }
        }
    }

    // Batch check for updates matching server loaders + MC version
    let mut updates: HashMap<String, VersionResponse> = HashMap::new();
    let mut update_body = serde_json::json!({
        "hashes": sha1s,
        "algorithm": "sha1",
    });
    if let Some(p) = platform {
        update_body["loaders"] = serde_json::json!(compatible_loaders(Some(p)));
    }
    if let Some(v) = mc_version {
        update_body["game_versions"] = serde_json::json!([v]);
    }
    if let Ok(resp) = client
        .post(format!("{API_BASE}/version_files/update"))
        .json(&update_body)
        .send()
        .await
        && resp.status().is_success()
        && let Ok(u) = resp.json::<HashMap<String, VersionResponse>>().await
    {
        updates = u;
    }

    let mut out = HashMap::new();
    for (hash, current) in map {
        let (slug, name, icon_url) = project_info
            .get(&current.project_id)
            .cloned()
            .unwrap_or_else(|| (current.project_id.clone(), current.name.clone(), None));

        let latest = updates.get(&hash).filter(|l| l.id != current.id);
        let latest_file = latest.and_then(|l| {
            l.files
                .iter()
                .find(|f| f.primary && f.filename.ends_with(".jar"))
                .or_else(|| l.files.first())
        });

        out.insert(
            hash,
            HashMatch {
                source: PluginSource::Modrinth,
                project_id: current.project_id,
                project_url: format!("https://modrinth.com/plugin/{slug}"),
                project_slug: slug,
                project_name: name,
                icon_url,
                version_id: current.id,
                version_number: current.version_number,
                latest_version_id: latest.map(|l| l.id.clone()),
                latest_version_number: latest.map(|l| l.version_number.clone()),
                latest_download_url: latest_file.map(|f| f.url.clone()),
                latest_filename: latest_file.map(|f| f.filename.clone()),
                latest_changelog: latest.and_then(|l| l.changelog.clone()),
            },
        );
    }

    Ok(out)
}
