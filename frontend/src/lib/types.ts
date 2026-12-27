export type PluginSource = 'modrinth' | 'curseforge' | 'hangar' | 'spigot' | 'url' | 'unknown';
export type ReleaseChannel = 'release' | 'beta' | 'alpha';

export interface SourcesConfig {
  modrinth: boolean;
  curseforge: boolean;
  curseforge_configured: boolean;
  hangar: boolean;
  spigot: boolean;
  direct_url: boolean;
  max_download_size_mb: number;
  backup_before_update: boolean;
}

export interface ServerDetection {
  detected_platform: string | null;
  detected_mc_version: string | null;
  detected_at: string | null;
  override_platform: string | null;
  override_mc_version: string | null;
  effective_platform: string | null;
  effective_mc_version: string | null;
  compatible_loaders: string[];
  target_dir: string;
  is_proxy: boolean;
  dirty_since_restart: boolean;
  last_update_check_at: string | null;
}

export interface PluginSummary {
  source: PluginSource;
  id: string;
  slug: string;
  name: string;
  summary: string;
  author: string;
  icon_url: string | null;
  project_url: string;
  downloads: number;
  updated_at: string | null;
  categories: string[];
  supported_platforms: string[];
  game_versions: string[];
  is_external: boolean;
  is_premium: boolean;
  price: string | null;
}

export interface PluginDetails extends PluginSummary {
  body: string;
  body_is_html: boolean;
  license: string | null;
  source_url: string | null;
  wiki_url: string | null;
  issues_url: string | null;
}

export interface PluginDependency {
  source: PluginSource;
  project_id: string;
  version_id: string | null;
  dependency_type: string;
  name: string | null;
}

export interface PluginVersion {
  id: string;
  name: string;
  version_number: string;
  channel: ReleaseChannel;
  changelog: string | null;
  date_published: string | null;
  game_versions: string[];
  loaders: string[];
  filename: string;
  download_url: string | null;
  file_size: number | null;
  sha1: string | null;
  sha256: string | null;
  sha512: string | null;
  dependencies: PluginDependency[];
  compatible: boolean;
  external_only: boolean;
}

export interface SourceError {
  source: PluginSource;
  message: string;
}

export interface SearchResult {
  items: PluginSummary[];
  total: number;
  source_errors: SourceError[];
}

export interface JarPluginMeta {
  name: string | null;
  version: string | null;
  description: string | null;
  authors: string[];
  api_version: string | null;
  website: string | null;
  depend: string[];
  softdepend: string[];
  folia_supported: boolean;
  descriptor: string | null;
}

export interface InstalledPlugin {
  id: string | null;
  filename: string;
  enabled: boolean;
  file_size: number;
  source: PluginSource;
  project_id: string | null;
  project_slug: string | null;
  project_name: string;
  project_url: string | null;
  icon_url: string | null;
  version_id: string | null;
  version_number: string | null;
  pinned: boolean;
  update_available: boolean;
  latest_version_id: string | null;
  latest_version_number: string | null;
  latest_download_url: string | null;
  latest_filename: string | null;
  latest_changelog: string | null;
  plugin_meta: JarPluginMeta;
  config_folder_exists: boolean;
  config_folder_name: string | null;
  installed_at: string | null;
  updated_at: string | null;
}

export interface HistoryEntry {
  id: string;
  action: string;
  source: PluginSource;
  project_id: string | null;
  project_name: string;
  filename: string;
  previous_filename: string | null;
  previous_version_id: string | null;
  previous_version_number: string | null;
  new_version_id: string | null;
  new_version_number: string | null;
  can_rollback: boolean;
  actor_uuid: string | null;
  created_at: string;
}

export interface PluginManifest {
  format_version: number;
  exported_at: string;
  platform: string | null;
  mc_version: string | null;
  plugins: {
    source: PluginSource;
    project_id: string;
    project_name: string;
    version_id: string | null;
    version_number: string | null;
    filename: string;
    enabled: boolean;
  }[];
}

export interface AdminSettings {
  curseforge_api_key_set: boolean;
  enable_modrinth: boolean;
  enable_curseforge: boolean;
  enable_hangar: boolean;
  enable_spigot: boolean;
  enable_direct_url: boolean;
  max_download_size_mb: number;
  background_update_checks: boolean;
  backup_before_update: boolean;
  allowed_extra_hosts: string[];
}

export interface AdminStatus {
  tracked_plugins: number;
  managed_servers: number;
  pending_updates: number;
  enabled_sources: string[];
  curseforge_configured: boolean;
}
