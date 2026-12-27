use compact_str::{CompactString, ToCompactString};
use serde::{Deserialize, Serialize};
use shared::extensions::settings::{
    ExtensionSettings, SettingsDeserializeExt, SettingsDeserializer, SettingsSerializeExt,
    SettingsSerializer,
};
use utoipa::ToSchema;

#[derive(Debug, Clone, ToSchema, Serialize, Deserialize)]
pub struct ExtensionSettingsData {
    pub curseforge_api_key: CompactString,
    pub enable_modrinth: bool,
    pub enable_curseforge: bool,
    pub enable_hangar: bool,
    pub enable_spigot: bool,
    pub enable_direct_url: bool,
    pub max_download_size_mb: u64,
    pub background_update_checks: bool,
    pub backup_before_update: bool,
    pub allowed_extra_hosts: Vec<CompactString>,
}

impl Default for ExtensionSettingsData {
    fn default() -> Self {
        Self {
            curseforge_api_key: CompactString::default(),
            enable_modrinth: true,
            enable_curseforge: true,
            enable_hangar: true,
            enable_spigot: true,
            enable_direct_url: false,
            max_download_size_mb: 100,
            background_update_checks: true,
            backup_before_update: false,
            allowed_extra_hosts: Vec::new(),
        }
    }
}

impl ExtensionSettingsData {
    pub fn max_download_bytes(&self) -> usize {
        let mb = self.max_download_size_mb.clamp(5, 512);
        (mb * 1024 * 1024) as usize
    }

    pub fn is_curseforge_available(&self) -> bool {
        self.enable_curseforge && !self.curseforge_api_key.trim().is_empty()
    }
}

#[async_trait::async_trait]
impl SettingsSerializeExt for ExtensionSettingsData {
    async fn serialize(
        &self,
        serializer: SettingsSerializer,
    ) -> Result<SettingsSerializer, anyhow::Error> {
        Ok(serializer
            .write_raw_encrypted_setting("curseforge_api_key", self.curseforge_api_key.clone())
            .await?
            .write_raw_setting("enable_modrinth", self.enable_modrinth.to_compact_string())
            .write_raw_setting(
                "enable_curseforge",
                self.enable_curseforge.to_compact_string(),
            )
            .write_raw_setting("enable_hangar", self.enable_hangar.to_compact_string())
            .write_raw_setting("enable_spigot", self.enable_spigot.to_compact_string())
            .write_raw_setting(
                "enable_direct_url",
                self.enable_direct_url.to_compact_string(),
            )
            .write_raw_setting(
                "max_download_size_mb",
                self.max_download_size_mb.to_compact_string(),
            )
            .write_raw_setting(
                "background_update_checks",
                self.background_update_checks.to_compact_string(),
            )
            .write_raw_setting(
                "backup_before_update",
                self.backup_before_update.to_compact_string(),
            )
            .write_serde_setting("allowed_extra_hosts", &self.allowed_extra_hosts)?)
    }
}

pub struct ExtensionSettingsDataDeserializer;

#[async_trait::async_trait]
impl SettingsDeserializeExt for ExtensionSettingsDataDeserializer {
    async fn deserialize_boxed(
        &self,
        mut deserializer: SettingsDeserializer<'_>,
    ) -> Result<ExtensionSettings, anyhow::Error> {
        let defaults = ExtensionSettingsData::default();

        let curseforge_api_key = deserializer
            .read_raw_encrypted_setting("curseforge_api_key")
            .await
            .ok()
            .flatten()
            .unwrap_or(defaults.curseforge_api_key);

        Ok(Box::new(ExtensionSettingsData {
            curseforge_api_key,
            enable_modrinth: deserializer
                .take_raw_setting("enable_modrinth")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.enable_modrinth),
            enable_curseforge: deserializer
                .take_raw_setting("enable_curseforge")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.enable_curseforge),
            enable_hangar: deserializer
                .take_raw_setting("enable_hangar")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.enable_hangar),
            enable_spigot: deserializer
                .take_raw_setting("enable_spigot")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.enable_spigot),
            enable_direct_url: deserializer
                .take_raw_setting("enable_direct_url")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.enable_direct_url),
            max_download_size_mb: deserializer
                .take_raw_setting("max_download_size_mb")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.max_download_size_mb)
                .clamp(5, 512),
            background_update_checks: deserializer
                .take_raw_setting("background_update_checks")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.background_update_checks),
            backup_before_update: deserializer
                .take_raw_setting("backup_before_update")
                .and_then(|s| s.parse().ok())
                .unwrap_or(defaults.backup_before_update),
            allowed_extra_hosts: deserializer
                .read_serde_setting("allowed_extra_hosts")
                .unwrap_or_else(|_| defaults.allowed_extra_hosts),
        }))
    }
}
