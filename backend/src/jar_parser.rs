use crate::models::JarPluginMeta;
use serde::Deserialize;
use std::io::{Cursor, Read};
use zip::ZipArchive;

#[derive(Debug, Deserialize)]
struct YamlPluginDescriptor {
    name: Option<String>,
    version: Option<serde_json::Value>,
    description: Option<String>,
    author: Option<String>,
    authors: Option<Vec<String>>,
    #[serde(rename = "api-version")]
    api_version: Option<serde_json::Value>,
    website: Option<String>,
    depend: Option<Vec<String>>,
    softdepend: Option<Vec<String>>,
    #[serde(rename = "folia-supported")]
    folia_supported: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct VelocityDescriptor {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    authors: Option<Vec<String>>,
    url: Option<String>,
    dependencies: Option<Vec<VelocityDependency>>,
}

#[derive(Debug, Deserialize)]
struct VelocityDependency {
    id: String,
    #[serde(default)]
    optional: bool,
}

fn value_to_string(v: serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Declared sizes can lie, so reads are capped too.
const MAX_DESCRIPTOR: u64 = 512 * 1024;

pub fn parse_jar_metadata(bytes: &[u8]) -> JarPluginMeta {
    let cursor = Cursor::new(bytes);
    let Ok(mut archive) = ZipArchive::new(cursor) else {
        return JarPluginMeta::default();
    };

    for (entry_name, kind) in [
        ("paper-plugin.yml", "paper"),
        ("plugin.yml", "bukkit"),
        ("bungee.yml", "bungee"),
    ] {
        if let Ok(mut file) = archive.by_name(entry_name) {
            if file.size() > 512 * 1024 {
                continue;
            }
            let mut content = String::new();
            if (&mut file).take(MAX_DESCRIPTOR).read_to_string(&mut content).is_ok()
                && let Ok(parsed) = serde_saphyr::from_str_with_options::<YamlPluginDescriptor>(
                    &content,
                    shared::utils::yaml_deserialize_options(),
                )
            {
                let mut authors = parsed.authors.unwrap_or_default();
                if authors.is_empty()
                    && let Some(a) = parsed.author
                {
                    authors.push(a);
                }
                return JarPluginMeta {
                    name: parsed.name,
                    version: parsed.version.and_then(value_to_string),
                    description: parsed.description,
                    authors,
                    api_version: parsed.api_version.and_then(value_to_string),
                    website: parsed.website,
                    depend: parsed.depend.unwrap_or_default(),
                    softdepend: parsed.softdepend.unwrap_or_default(),
                    folia_supported: parsed.folia_supported.unwrap_or(false),
                    descriptor: Some(kind.to_string()),
                };
            }
        }
    }

    if let Ok(mut file) = archive.by_name("velocity-plugin.json")
        && file.size() <= 512 * 1024
    {
        let mut content = String::new();
        if (&mut file).take(MAX_DESCRIPTOR).read_to_string(&mut content).is_ok()
            && let Ok(parsed) = serde_json::from_str::<VelocityDescriptor>(&content)
        {
            let mut depend = Vec::new();
            let mut softdepend = Vec::new();
            for dep in parsed.dependencies.unwrap_or_default() {
                if dep.optional {
                    softdepend.push(dep.id);
                } else {
                    depend.push(dep.id);
                }
            }
            return JarPluginMeta {
                name: parsed.name.or(parsed.id),
                version: parsed.version,
                description: parsed.description,
                authors: parsed.authors.unwrap_or_default(),
                api_version: None,
                website: parsed.url,
                depend,
                softdepend,
                folia_supported: false,
                descriptor: Some("velocity".to_string()),
            };
        }
    }

    JarPluginMeta::default()
}
