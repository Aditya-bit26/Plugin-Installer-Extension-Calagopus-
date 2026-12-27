use crate::{
    detector::version_compatible,
    models::{
        PluginDetails, PluginSource, PluginSummary, PluginVersion, ReleaseChannel, SearchQuery,
    },
    security::http_err,
};
use axum::http::StatusCode;
use serde::Deserialize;

const API_BASE: &str = "https://api.spiget.org/v2";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpigetResource {
    id: u64,
    name: String,
    tag: Option<String>,
    downloads: Option<u64>,
    update_date: Option<i64>,
    external: Option<bool>,
    premium: Option<bool>,
    price: Option<f64>,
    currency: Option<String>,
    tested_versions: Option<Vec<String>>,
    icon: Option<SpigetIcon>,
    file: Option<SpigetFile>,
    author: Option<SpigetAuthor>,
    source_code_link: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct SpigetIcon {
    url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpigetFile {
    #[serde(rename = "type")]
    file_type: Option<String>,
    size: Option<f64>,
    size_unit: Option<String>,
    external_url: Option<String>,
}

#[derive(Deserialize)]
struct SpigetAuthor {
    id: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpigetVersion {
    id: u64,
    name: String,
    release_date: Option<i64>,
}

fn timestamp_to_iso(ts: Option<i64>) -> Option<String> {
    ts.and_then(|t| chrono::DateTime::from_timestamp(t, 0).map(|d| d.to_rfc3339()))
}

fn resource_to_summary(r: SpigetResource) -> PluginSummary {
    let is_premium = r.premium.unwrap_or(false);
    let is_external = r.external.unwrap_or(false)
        || r.file
            .as_ref()
            .and_then(|f| f.file_type.as_deref())
            .is_some_and(|t| t.eq_ignore_ascii_case("external"));
    let price = if is_premium {
        r.price.map(|p| {
            format!(
                "{:.2} {}",
                p,
                r.currency.as_deref().unwrap_or("USD")
            )
        })
    } else {
        None
    };

    let icon_url = r.icon.and_then(|i| {
        i.url.filter(|u| !u.is_empty()).map(|u| {
            if u.starts_with("http") {
                u
            } else {
                format!("https://www.spigotmc.org/{u}")
            }
        })
    });

    PluginSummary {
        source: PluginSource::Spigot,
        id: r.id.to_string(),
        slug: r.id.to_string(),
        name: r.name,
        summary: r.tag.unwrap_or_default(),
        author: r
            .author
            .and_then(|a| a.id.map(|id| format!("Author #{id}")))
            .unwrap_or_else(|| "SpigotMC".to_string()),
        icon_url,
        project_url: format!("https://www.spigotmc.org/resources/{}/", r.id),
        downloads: r.downloads.unwrap_or(0),
        updated_at: timestamp_to_iso(r.update_date),
        categories: Vec::new(),
        supported_platforms: vec!["spigot".into(), "paper".into(), "bukkit".into()],
        game_versions: r.tested_versions.unwrap_or_default(),
        is_external,
        is_premium,
        price,
    }
}

pub async fn search(
    client: &reqwest::Client,
    query: &SearchQuery,
) -> Result<(Vec<PluginSummary>, u64), anyhow::Error> {
    let sort = match query.sort.as_str() {
        "downloads" => "-downloads",
        "updated" => "-updateDate",
        "newest" => "-releaseDate",
        _ => "-downloads",
    };

    let size = query.limit.clamp(1, 50);
    let page = (query.offset / size) + 1;

    let url = if query.query.trim().is_empty() {
        format!("{API_BASE}/resources/free")
    } else {
        format!(
            "{API_BASE}/search/resources/{}",
            urlencoding::encode(query.query.trim())
        )
    };

    let resp = client
        .get(&url)
        .query(&[
            ("size", size.to_string()),
            ("page", page.to_string()),
            ("sort", sort.to_string()),
            (
                "fields",
                "id,name,tag,downloads,updateDate,external,premium,price,currency,testedVersions,icon,file,author".to_string(),
            ),
        ])
        .send()
        .await?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok((Vec::new(), 0));
    }

    let resources = resp
        .error_for_status()?
        .json::<Vec<SpigetResource>>()
        .await?;

    let mut items: Vec<PluginSummary> = resources
        .into_iter()
        .filter(|r| {
            // If a specific MC version is requested, prefer resources listing it (or with no testedVersions declared)
            match query.mc_version.as_deref() {
                Some(ver) if !ver.trim().is_empty() => {
                    let tv = r.tested_versions.as_deref().unwrap_or(&[]);
                    tv.is_empty() || version_compatible(Some(ver), tv)
                }
                _ => true,
            }
        })
        .map(resource_to_summary)
        .collect();

    if items.len() > size as usize {
        items.truncate(size as usize);
    }
    let approx_total = items.len() as u64 + if items.len() as u32 >= size { 100 } else { 0 };

    Ok((items, approx_total))
}

pub async fn get_project(
    client: &reqwest::Client,
    project_id: &str,
) -> Result<PluginDetails, anyhow::Error> {
    let id: u64 = project_id
        .trim()
        .parse()
        .map_err(|_| http_err(StatusCode::BAD_REQUEST, "Invalid SpigotMC resource ID."))?;

    let resp = client
        .get(format!("{API_BASE}/resources/{id}"))
        .send()
        .await?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(http_err(
            StatusCode::NOT_FOUND,
            "SpigotMC resource not found.",
        ));
    }
    let r = resp.error_for_status()?.json::<SpigetResource>().await?;
    let source_url = r.source_code_link.clone();
    let body_b64 = r.description.clone().unwrap_or_default();

    let body = if !body_b64.is_empty() {
        // Spiget returns base64-encoded HTML description
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(body_b64.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_else(|| r.tag.clone().unwrap_or_default())
    } else {
        r.tag.clone().unwrap_or_default()
    };

    Ok(PluginDetails {
        summary: resource_to_summary(r),
        body,
        body_is_html: true,
        license: None,
        source_url,
        wiki_url: None,
        issues_url: None,
    })
}

pub async fn get_versions(
    client: &reqwest::Client,
    project_id: &str,
    _platform: Option<&str>,
    mc_version: Option<&str>,
) -> Result<Vec<PluginVersion>, anyhow::Error> {
    let id: u64 = project_id
        .trim()
        .parse()
        .map_err(|_| http_err(StatusCode::BAD_REQUEST, "Invalid SpigotMC resource ID."))?;

    let resource = client
        .get(format!("{API_BASE}/resources/{id}"))
        .send()
        .await?
        .error_for_status()?
        .json::<SpigetResource>()
        .await?;

    let is_external = resource.premium.unwrap_or(false)
        || resource.external.unwrap_or(false)
        || resource
            .file
            .as_ref()
            .and_then(|f| f.file_type.as_deref())
            .is_some_and(|t| t.eq_ignore_ascii_case("external"));

    let tested_versions = resource.tested_versions.clone().unwrap_or_default();
    let file_size = resource.file.as_ref().and_then(|f| {
        let s = f.size?;
        let mult = match f.size_unit.as_deref().unwrap_or("B") {
            "KB" => 1024.0,
            "MB" => 1024.0 * 1024.0,
            _ => 1.0,
        };
        Some((s * mult) as u64)
    });
    let external_url = resource
        .file
        .as_ref()
        .and_then(|f| f.external_url.clone());

    let versions = client
        .get(format!("{API_BASE}/resources/{id}/versions"))
        .query(&[("size", "25"), ("sort", "-releaseDate")])
        .send()
        .await?
        .error_for_status()?
        .json::<Vec<SpigetVersion>>()
        .await?;

    let compatible = tested_versions.is_empty() || version_compatible(mc_version, &tested_versions);
    let safe_name: String = resource
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let base_name = if safe_name.is_empty() {
        format!("spigot-{id}")
    } else {
        safe_name
    };

    Ok(versions
        .into_iter()
        .map(|v| {
            let download_url = if is_external {
                external_url.clone()
            } else {
                Some(format!(
                    "{API_BASE}/resources/{id}/versions/{}/download",
                    v.id
                ))
            };

            PluginVersion {
                id: v.id.to_string(),
                name: v.name.clone(),
                version_number: v.name.clone(),
                channel: ReleaseChannel::from_label(&v.name),
                changelog: None,
                date_published: timestamp_to_iso(v.release_date),
                game_versions: tested_versions.clone(),
                loaders: vec!["spigot".into(), "paper".into(), "bukkit".into()],
                filename: format!("{base_name}-{}.jar", v.name),
                download_url,
                file_size,
                sha1: None,
                sha256: None,
                sha512: None,
                dependencies: Vec::new(),
                compatible,
                external_only: is_external,
            }
        })
        .collect())
}
