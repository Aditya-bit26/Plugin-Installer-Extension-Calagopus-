use crate::{
    detector::version_compatible,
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

const API_BASE: &str = "https://api.curseforge.com/v1";
const MINECRAFT_GAME_ID: &str = "432";
const BUKKIT_PLUGINS_CLASS_ID: &str = "5";

#[derive(Deserialize)]
struct SearchResponse {
    data: Vec<CfMod>,
    pagination: CfPagination,
}

#[derive(Deserialize)]
struct CfPagination {
    #[serde(rename = "totalCount")]
    total_count: u64,
}

#[derive(Deserialize)]
struct ModResponse {
    data: CfMod,
}

#[derive(Deserialize)]
struct DescriptionResponse {
    data: String,
}

#[derive(Deserialize)]
struct FilesResponse {
    data: Vec<CfFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMod {
    id: u64,
    name: String,
    slug: String,
    summary: String,
    download_count: f64,
    date_modified: Option<String>,
    allow_mod_distribution: Option<bool>,
    logo: Option<CfLogo>,
    links: Option<CfLinks>,
    authors: Option<Vec<CfAuthor>>,
    categories: Option<Vec<CfCategory>>,
    latest_files_indexes: Option<Vec<CfFileIndex>>,
}

#[derive(Deserialize)]
struct CfLogo {
    url: Option<String>,
    #[serde(rename = "thumbnailUrl")]
    thumbnail_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLinks {
    website_url: Option<String>,
    source_url: Option<String>,
    wiki_url: Option<String>,
    issues_url: Option<String>,
}

#[derive(Deserialize)]
struct CfAuthor {
    name: String,
}

#[derive(Deserialize)]
struct CfCategory {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFileIndex {
    game_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFile {
    id: u64,
    mod_id: u64,
    display_name: String,
    file_name: String,
    release_type: u8,
    file_date: Option<String>,
    file_length: u64,
    download_url: Option<String>,
    game_versions: Option<Vec<String>>,
    hashes: Option<Vec<CfHash>>,
    dependencies: Option<Vec<CfDependency>>,
}

#[derive(Deserialize)]
struct CfHash {
    value: String,
    algo: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfDependency {
    mod_id: u64,
    relation_type: u8,
}

#[derive(Deserialize)]
struct FingerprintsResponse {
    data: FingerprintsData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintsData {
    exact_matches: Vec<FingerprintMatch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FingerprintMatch {
    id: u64,
    file: CfFile,
    latest_files: Option<Vec<CfFile>>,
}

fn release_type_to_channel(rt: u8) -> ReleaseChannel {
    match rt {
        1 => ReleaseChannel::Release,
        2 => ReleaseChannel::Beta,
        _ => ReleaseChannel::Alpha,
    }
}

fn mod_to_summary(m: CfMod) -> PluginSummary {
    let project_url = m
        .links
        .as_ref()
        .and_then(|l| l.website_url.clone())
        .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/bukkit-plugins/{}", m.slug));
    let author = m
        .authors
        .and_then(|a| a.into_iter().next().map(|x| x.name))
        .unwrap_or_else(|| "CurseForge".to_string());
    let icon_url = m
        .logo
        .and_then(|l| l.thumbnail_url.or(l.url));
    let categories = m
        .categories
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.name)
        .collect();
    let game_versions = m
        .latest_files_indexes
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| i.game_version)
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();

    PluginSummary {
        source: PluginSource::Curseforge,
        id: m.id.to_string(),
        slug: m.slug,
        name: m.name,
        summary: m.summary,
        author,
        icon_url,
        project_url,
        downloads: m.download_count.max(0.0) as u64,
        updated_at: m.date_modified,
        categories,
        supported_platforms: vec!["bukkit".into(), "spigot".into(), "paper".into()],
        game_versions,
        is_external: m.allow_mod_distribution == Some(false),
        is_premium: false,
        price: None,
    }
}

pub async fn search(
    client: &reqwest::Client,
    api_key: &str,
    query: &SearchQuery,
) -> Result<(Vec<PluginSummary>, u64), anyhow::Error> {
    let sort_field = match query.sort.as_str() {
        "downloads" => "6",
        "updated" => "3",
        "newest" => "11",
        _ => "2",
    };

    let mut params = vec![
        ("gameId", MINECRAFT_GAME_ID.to_string()),
        ("classId", BUKKIT_PLUGINS_CLASS_ID.to_string()),
        ("searchFilter", query.query.clone()),
        ("sortField", sort_field.to_string()),
        ("sortOrder", "desc".to_string()),
        ("pageSize", query.limit.clamp(1, 50).to_string()),
        ("index", query.offset.to_string()),
    ];

    if let Some(ver) = &query.mc_version
        && !ver.trim().is_empty()
    {
        params.push(("gameVersion", ver.trim().to_string()));
    }

    let resp = client
        .get(format!("{API_BASE}/mods/search"))
        .header("x-api-key", api_key.trim())
        .query(&params)
        .send()
        .await?
        .error_for_status()?
        .json::<SearchResponse>()
        .await?;

    let items = resp.data.into_iter().map(mod_to_summary).collect();
    Ok((items, resp.pagination.total_count))
}

pub async fn get_project(
    client: &reqwest::Client,
    api_key: &str,
    project_id: &str,
) -> Result<PluginDetails, anyhow::Error> {
    let id: u64 = project_id
        .trim()
        .parse()
        .map_err(|_| http_err(StatusCode::BAD_REQUEST, "Invalid CurseForge project ID."))?;

    let mod_resp = client
        .get(format!("{API_BASE}/mods/{id}"))
        .header("x-api-key", api_key.trim())
        .send()
        .await?;
    if mod_resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(
            StatusCode::NOT_FOUND,
            "CurseForge plugin not found.",
        ));
    }
    let m = mod_resp.error_for_status()?.json::<ModResponse>().await?.data;

    let body = client
        .get(format!("{API_BASE}/mods/{id}/description"))
        .header("x-api-key", api_key.trim())
        .send()
        .await
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| Some(r.json::<DescriptionResponse>()))
        .map_or(None, |f| Some(f));

    let body_html = match body {
        Some(fut) => fut.await.ok().map(|d| d.data).unwrap_or_default(),
        None => m.summary.clone(),
    };

    let source_url = m.links.as_ref().and_then(|l| l.source_url.clone());
    let wiki_url = m.links.as_ref().and_then(|l| l.wiki_url.clone());
    let issues_url = m.links.as_ref().and_then(|l| l.issues_url.clone());

    Ok(PluginDetails {
        summary: mod_to_summary(m),
        body: body_html,
        body_is_html: true,
        license: None,
        source_url,
        wiki_url,
        issues_url,
    })
}

pub async fn get_versions(
    client: &reqwest::Client,
    api_key: &str,
    project_id: &str,
    _platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<Vec<PluginVersion>, anyhow::Error> {
    let id: u64 = project_id
        .trim()
        .parse()
        .map_err(|_| http_err(StatusCode::BAD_REQUEST, "Invalid CurseForge project ID."))?;

    let resp = client
        .get(format!("{API_BASE}/mods/{id}/files"))
        .header("x-api-key", api_key.trim())
        .query(&[("pageSize", "50")])
        .send()
        .await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(
            StatusCode::NOT_FOUND,
            "CurseForge plugin not found.",
        ));
    }
    let files = resp.error_for_status()?.json::<FilesResponse>().await?.data;

    Ok(files
        .into_iter()
        .map(|f| {
            let game_versions: Vec<String> = f
                .game_versions
                .unwrap_or_default()
                .into_iter()
                .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
                .collect();

            let compatible = if game_versions.is_empty() {
                true
            } else {
                version_compatible(mc_version, &game_versions)
            };

            let sha1 = f
                .hashes
                .as_ref()
                .and_then(|hs| hs.iter().find(|h| h.algo == 1).map(|h| h.value.clone()));

            let dependencies = f
                .dependencies
                .unwrap_or_default()
                .into_iter()
                .filter_map(|d| {
                    let dep_type = match d.relation_type {
                        3 => "required",
                        2 => "optional",
                        5 => "incompatible",
                        _ => return None,
                    };
                    Some(PluginDependency {
                        source: PluginSource::Curseforge,
                        project_id: d.mod_id.to_string(),
                        version_id: None,
                        dependency_type: dep_type.to_string(),
                        name: None,
                    })
                })
                .collect();

            // Recover CurseForge CDN URL only if project allows distribution; otherwise mark external_only
            let external_only = f.download_url.is_none();

            PluginVersion {
                id: f.id.to_string(),
                name: f.display_name,
                version_number: f
                    .file_name
                    .trim_end_matches(".jar")
                    .to_string(),
                channel: release_type_to_channel(f.release_type),
                changelog: None,
                date_published: f.file_date,
                game_versions,
                loaders: vec!["bukkit".into(), "spigot".into(), "paper".into()],
                filename: f.file_name,
                download_url: f.download_url,
                file_size: Some(f.file_length),
                sha1,
                sha256: None,
                sha512: None,
                dependencies,
                compatible,
                external_only,
            }
        })
        .collect())
}

pub async fn lookup_by_fingerprints(
    client: &reqwest::Client,
    api_key: &str,
    fingerprints: &[u32],
) -> Result<HashMap<u32, HashMatch>, anyhow::Error> {
    let body = serde_json::json!({ "fingerprints": fingerprints });
    let resp = client
        .post(format!("{API_BASE}/fingerprints/{MINECRAFT_GAME_ID}"))
        .header("x-api-key", api_key.trim())
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json::<FingerprintsResponse>()
        .await?;

    let mut out = HashMap::new();
    for m in resp.data.exact_matches {
        let mod_id = m.file.mod_id;
        let latest = m
            .latest_files
            .unwrap_or_default()
            .into_iter()
            .find(|f| f.id != m.file.id && f.release_type == 1 && f.download_url.is_some());

        let Ok(fp) = u32::try_from(m.id) else {
            continue;
        };
        out.insert(
            fp,
            HashMatch {
                source: PluginSource::Curseforge,
                project_id: mod_id.to_string(),
                project_slug: mod_id.to_string(),
                project_name: m.file.display_name.clone(),
                project_url: format!("https://www.curseforge.com/projects/{mod_id}"),
                icon_url: None,
                version_id: m.file.id.to_string(),
                version_number: m.file.display_name,
                latest_version_id: latest.as_ref().map(|f| f.id.to_string()),
                latest_version_number: latest.as_ref().map(|f| f.display_name.clone()),
                latest_download_url: latest.as_ref().and_then(|f| f.download_url.clone()),
                latest_filename: latest.as_ref().map(|f| f.file_name.clone()),
                latest_changelog: None,
            },
        );
    }

    Ok(out)
}
