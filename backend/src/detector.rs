use regex::Regex;
use shared::models::server::Server;
use std::collections::HashSet;
use tokio::io::AsyncReadExt;

#[derive(Debug, Clone, Default)]
pub struct DetectionOutcome {
    pub platform: Option<String>,
    pub mc_version: Option<String>,
}

pub fn compatible_loaders(platform: Option<&str>) -> Vec<String> {
    match platform.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("purpur") => vec!["purpur", "paper", "spigot", "bukkit"],
        Some("pufferfish") => vec!["pufferfish", "paper", "spigot", "bukkit"],
        Some("leaves") => vec!["leaves", "paper", "spigot", "bukkit"],
        Some("folia") => vec!["folia", "paper"],
        Some("paper") => vec!["paper", "spigot", "bukkit"],
        Some("spigot") => vec!["spigot", "bukkit"],
        Some("bukkit") | Some("craftbukkit") => vec!["bukkit"],
        Some("velocity") => vec!["velocity"],
        Some("waterfall") => vec!["waterfall", "bungeecord"],
        Some("bungeecord") => vec!["bungeecord"],
        Some("arclight") | Some("mohist") => vec!["paper", "spigot", "bukkit"],
        _ => vec![
            "paper", "purpur", "spigot", "bukkit", "folia", "velocity", "waterfall", "bungeecord",
        ],
    }
    .into_iter()
    .map(String::from)
    .collect()
}

pub fn is_proxy_platform(platform: Option<&str>) -> bool {
    matches!(
        platform.map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("velocity" | "waterfall" | "bungeecord")
    )
}

pub fn version_compatible(target_mc: Option<&str>, supported: &[String]) -> bool {
    let Some(target) = target_mc.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    if supported.is_empty() {
        return false;
    }

    let target_minor = target
        .split('.')
        .take(2)
        .collect::<Vec<_>>()
        .join(".");

    supported.iter().any(|ver| {
        let v = ver.trim().trim_end_matches(".x").trim_end_matches(".*");
        if v.eq_ignore_ascii_case(target) {
            return true;
        }
        if v.eq_ignore_ascii_case(&target_minor) {
            return true;
        }
        // e.g. "1.21" matching "1.21.1" or vice versa for minor series in Hangar/Spigot
        if let Some(rest) = target.strip_prefix(v)
            && rest.starts_with('.')
        {
            return true;
        }
        false
    })
}

pub fn loader_compatible(target_platform: Option<&str>, loaders: &[String]) -> bool {
    let Some(platform) = target_platform.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    if loaders.is_empty() {
        return true;
    }
    let allowed = compatible_loaders(Some(platform));
    loaders.iter().any(|loader| {
        let l = loader.to_ascii_lowercase();
        allowed.iter().any(|a| a == &l)
    })
}

async fn read_small_file(
    client: &wings_api::client::WingsClient,
    server: &Server,
    path: &str,
    max_bytes: usize,
) -> Option<String> {
    let reader = client
        .get_servers_server_files_contents(
            server.uuid,
            &wings_api::servers_server_files_contents::get::Query {
                file: Some(path.into()),
                max_size: Some(max_bytes as u64),
                ignored: server.subuser_ignored_files.clone(),
                ..Default::default()
            },
        )
        .await
        .ok()?;

    let mut out = Vec::new();
    let _ = reader.take(max_bytes as u64).read_to_end(&mut out).await;
    String::from_utf8(out).ok()
}

pub async fn list_dir_names(
    client: &wings_api::client::WingsClient,
    server: &Server,
    dir: &str,
) -> Result<Vec<wings_api::DirectoryEntry>, anyhow::Error> {
    let mut entries = Vec::new();
    let mut page = 1u64;

    loop {
        let resp = match client
            .get_servers_server_files_list(
                server.uuid,
                &wings_api::servers_server_files_list::get::Query {
                    directory: Some(dir.into()),
                    ignored: server.subuser_ignored_files.clone(),
                    per_page: Some(250),
                    page: Some(page),
                    sort: Some(wings_api::DirectorySortingMode::NameAsc),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(resp) => resp,
            // a directory that does not exist yet is genuinely empty
            Err(wings_api::client::ApiHttpError::Http(status, _))
                if status.as_u16() == 404 =>
            {
                break;
            }
            Err(err) => return Err(err.into()),
        };

        let fetched = resp.entries.len();
        entries.extend(resp.entries);
        if fetched < 250 || entries.len() as u64 >= resp.total {
            break;
        }
        page += 1;
        if page > 20 {
            return Err(anyhow::anyhow!("Directory {dir} has too many entries to list."));
        }
    }

    Ok(entries)
}

pub async fn detect_server_environment(
    database: &shared::database::Database,
    server: &Server,
) -> Result<DetectionOutcome, anyhow::Error> {
    let client = server
        .node
        .fetch_cached(database)
        .await?
        .api_client(database)
        .await?;
    let root_entries = list_dir_names(&client, server, "/").await?;
    let root_names: HashSet<String> = root_entries
        .iter()
        .map(|e| e.name.to_ascii_lowercase().to_string())
        .collect();

    let config_entries = if root_names.contains("config") {
        list_dir_names(&client, server, "/config").await?
    } else {
        Vec::new()
    };
    let config_names: HashSet<String> = config_entries
        .iter()
        .map(|e| e.name.to_ascii_lowercase().to_string())
        .collect();

    let mut outcome = DetectionOutcome::default();

    // 1. Check .mcvc-type.json marker (MC Version Chooser compatibility)
    if root_names.contains(".mcvc-type.json")
        && let Some(content) = read_small_file(&client, server, "/.mcvc-type.json", 16 * 1024).await
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&content)
    {
        if let Some(t) = val
            .get("type")
            .or_else(|| val.get("software"))
            .and_then(|v| v.as_str())
        {
            outcome.platform = Some(t.to_ascii_lowercase());
        }
        if let Some(v) = val.get("version").and_then(|v| v.as_str()) {
            outcome.mc_version = Some(v.to_string());
        }
    }

    // 2. Deterministic fork/loader detection (most specific first)
    if outcome.platform.is_none() {
        outcome.platform = if root_names.contains("arclight.conf") {
            Some("arclight".into())
        } else if root_names.contains("mohist-config") {
            Some("mohist".into())
        } else if root_names.contains("velocity.toml") {
            Some("velocity".into())
        } else if root_names.contains("waterfall.yml") {
            Some("waterfall".into())
        } else if root_names.contains("purpur.yml") {
            Some("purpur".into())
        } else if root_names.contains("pufferfish.yml") {
            Some("pufferfish".into())
        } else if root_names.contains("leaves.yml") {
            Some("leaves".into())
        } else if config_names.contains("folia-global.yml") {
            Some("folia".into())
        } else if config_names.contains("paper-global.yml") || root_names.contains("paper.yml") {
            Some("paper".into())
        } else if root_names.contains("spigot.yml") {
            Some("spigot".into())
        } else if root_names.contains("bukkit.yml") {
            Some("bukkit".into())
        } else if root_names.contains("config.yml")
            && let Some(cfg) = read_small_file(&client, server, "/config.yml", 16 * 1024).await
            && (cfg.contains("listeners:") && cfg.contains("network_compression_threshold"))
        {
            Some("bungeecord".into())
        } else {
            // Check jar filenames as a fallback hint
            root_names.iter().find_map(|name| {
                if !name.ends_with(".jar") {
                    return None;
                }
                for fork in [
                    "purpur",
                    "pufferfish",
                    "leaves",
                    "folia",
                    "paper",
                    "spigot",
                    "velocity",
                    "waterfall",
                    "bungeecord",
                ] {
                    if name.contains(fork) {
                        return Some(fork.to_string());
                    }
                }
                None
            })
        };
    }

    // 3. Version detection: version.json -> logs/latest.log -> root jar filename
    if outcome.mc_version.is_none()
        && root_names.contains("version.json")
        && let Some(content) = read_small_file(&client, server, "/version.json", 64 * 1024).await
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&content)
        && let Some(id) = val.get("id").and_then(|v| v.as_str())
    {
        outcome.mc_version = extract_mc_version(id);
    }

    if outcome.mc_version.is_none()
        && root_names.contains("logs")
        && let Some(log) =
            read_small_file(&client, server, "/logs/latest.log", 256 * 1024).await
    {
        let patterns = [
            r"Starting [Mm]inecraft server version\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?)",
            r"for [Mm]inecraft\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?)",
            r"This server is running .*?version\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?)",
        ];
        for pattern in patterns {
            if let Ok(re) = Regex::new(pattern)
                && let Some(cap) = re.captures(&log)
            {
                outcome.mc_version = Some(cap[1].to_string());
                break;
            }
        }
    }

    if outcome.mc_version.is_none() {
        for name in &root_names {
            if name.ends_with(".jar")
                && let Some(v) = extract_mc_version(name)
            {
                outcome.mc_version = Some(v);
                break;
            }
        }
    }

    Ok(outcome)
}

fn extract_mc_version(text: &str) -> Option<String> {
    let re = Regex::new(r"((?:1|2\d)\.\d{1,2}(?:\.\d{1,2})?)").ok()?;
    re.captures(text).map(|cap| cap[1].to_string())
}
