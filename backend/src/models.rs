use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginSource {
    Modrinth,
    Curseforge,
    Hangar,
    Spigot,
    Url,
    Unknown,
}

impl PluginSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modrinth => "modrinth",
            Self::Curseforge => "curseforge",
            Self::Hangar => "hangar",
            Self::Spigot => "spigot",
            Self::Url => "url",
            Self::Unknown => "unknown",
        }
    }
}

impl FromStr for PluginSource {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "modrinth" => Ok(Self::Modrinth),
            "curseforge" | "cf" => Ok(Self::Curseforge),
            "hangar" => Ok(Self::Hangar),
            "spigot" | "spiget" => Ok(Self::Spigot),
            "url" | "direct" => Ok(Self::Url),
            _ => Ok(Self::Unknown),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    Release,
    Beta,
    Alpha,
}

impl ReleaseChannel {
    pub fn from_label(label: &str) -> Self {
        let lower = label.to_ascii_lowercase();
        if lower.contains("alpha") || lower.contains("snapshot") || lower.contains("dev") {
            Self::Alpha
        } else if lower.contains("beta") || lower.contains("rc") || lower.contains("pre") {
            Self::Beta
        } else {
            Self::Release
        }
    }
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginSummary {
    pub source: PluginSource,
    pub id: String,
    pub slug: String,
    pub name: String,
    pub summary: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub project_url: String,
    pub downloads: u64,
    pub updated_at: Option<String>,
    pub categories: Vec<String>,
    pub supported_platforms: Vec<String>,
    pub game_versions: Vec<String>,
    pub is_external: bool,
    pub is_premium: bool,
    pub price: Option<String>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginDetails {
    #[serde(flatten)]
    pub summary: PluginSummary,
    pub body: String,
    pub body_is_html: bool,
    pub license: Option<String>,
    pub source_url: Option<String>,
    pub wiki_url: Option<String>,
    pub issues_url: Option<String>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginDependency {
    pub source: PluginSource,
    pub project_id: String,
    pub version_id: Option<String>,
    pub dependency_type: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginVersion {
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub channel: ReleaseChannel,
    pub changelog: Option<String>,
    pub date_published: Option<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub filename: String,
    pub download_url: Option<String>,
    pub file_size: Option<u64>,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub sha512: Option<String>,
    pub dependencies: Vec<PluginDependency>,
    pub compatible: bool,
    pub external_only: bool,
}

#[derive(Debug, Clone, Default, ToSchema, Serialize, Deserialize)]
pub struct JarPluginMeta {
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Vec<String>,
    pub api_version: Option<String>,
    pub website: Option<String>,
    pub depend: Vec<String>,
    pub softdepend: Vec<String>,
    pub folia_supported: bool,
    pub descriptor: Option<String>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct ServerDetectionDto {
    pub detected_platform: Option<String>,
    pub detected_mc_version: Option<String>,
    pub detected_at: Option<DateTime<Utc>>,
    pub override_platform: Option<String>,
    pub override_mc_version: Option<String>,
    pub effective_platform: Option<String>,
    pub effective_mc_version: Option<String>,
    pub compatible_loaders: Vec<String>,
    pub target_dir: String,
    pub is_proxy: bool,
    pub dirty_since_restart: bool,
    pub last_update_check_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct InstalledPluginDto {
    pub id: Option<Uuid>,
    pub filename: String,
    pub enabled: bool,
    pub file_size: u64,
    pub source: PluginSource,
    pub project_id: Option<String>,
    pub project_slug: Option<String>,
    pub project_name: String,
    pub project_url: Option<String>,
    pub icon_url: Option<String>,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub pinned: bool,
    pub update_available: bool,
    pub latest_version_id: Option<String>,
    pub latest_version_number: Option<String>,
    pub latest_download_url: Option<String>,
    pub latest_filename: Option<String>,
    pub latest_changelog: Option<String>,
    pub plugin_meta: JarPluginMeta,
    pub config_folder_exists: bool,
    pub config_folder_name: Option<String>,
    pub installed_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct HistoryEntryDto {
    pub id: Uuid,
    pub action: String,
    pub source: PluginSource,
    pub project_id: Option<String>,
    pub project_name: String,
    pub filename: String,
    pub previous_filename: Option<String>,
    pub previous_version_id: Option<String>,
    pub previous_version_number: Option<String>,
    pub new_version_id: Option<String>,
    pub new_version_number: Option<String>,
    pub can_rollback: bool,
    pub actor_uuid: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginManifestEntry {
    pub source: PluginSource,
    pub project_id: String,
    pub project_name: String,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub filename: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct PluginManifestDto {
    pub format_version: u32,
    pub exported_at: DateTime<Utc>,
    pub platform: Option<String>,
    pub mc_version: Option<String>,
    pub plugins: Vec<PluginManifestEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub query: String,
    pub platform: Option<String>,
    pub mc_version: Option<String>,
    pub category: Option<String>,
    pub sort: String,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchPageResult {
    pub items: Vec<PluginSummary>,
    pub total: u64,
    pub source_errors: Vec<SourceErrorDto>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SourceErrorDto {
    pub source: PluginSource,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedJar {
    pub bytes: Vec<u8>,
    pub sha1: String,
    pub sha256: String,
    pub sha512: String,
    pub curseforge_fingerprint: u32,
}
