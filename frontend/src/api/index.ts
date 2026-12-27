import { axiosInstance } from '@/api/axios.ts';
import type {
  AdminSettings,
  AdminStatus,
  HistoryEntry,
  InstalledPlugin,
  PluginDetails,
  PluginManifest,
  PluginSource,
  PluginVersion,
  SearchResult,
  ServerDetection,
  SourcesConfig,
} from '../lib/types.ts';

const ADMIN_BASE = '/api/admin/extensions/dev.adi.plugininstaller';

export async function getAdminSettings(): Promise<AdminSettings> {
  const { data } = await axiosInstance.get<AdminSettings>(`${ADMIN_BASE}/settings`);
  return data;
}

export async function updateAdminSettings(payload: Record<string, unknown>): Promise<AdminSettings> {
  const { data } = await axiosInstance.put<AdminSettings>(`${ADMIN_BASE}/settings`, payload);
  return data;
}

export async function getAdminStatus(): Promise<AdminStatus> {
  const { data } = await axiosInstance.get<AdminStatus>(`${ADMIN_BASE}/status`);
  return data;
}

export async function getSources(uuid: string): Promise<SourcesConfig> {
  const { data } = await axiosInstance.get<SourcesConfig>(`/api/client/servers/${uuid}/plugins/sources`);
  return data;
}

export async function detectServer(uuid: string, refresh = false): Promise<ServerDetection> {
  const { data } = await axiosInstance.get<ServerDetection>(`/api/client/servers/${uuid}/plugins/detect`, {
    params: refresh ? { refresh: true } : undefined,
  });
  return data;
}

export async function saveOverride(
  uuid: string,
  platform: string | null,
  mcVersion: string | null,
): Promise<ServerDetection> {
  const { data } = await axiosInstance.put<ServerDetection>(`/api/client/servers/${uuid}/plugins/override`, {
    platform,
    mc_version: mcVersion,
  });
  return data;
}

export async function getGameVersions(uuid: string): Promise<string[]> {
  const { data } = await axiosInstance.get<{ versions: string[] }>(`/api/client/servers/${uuid}/plugins/game-versions`);
  return data.versions;
}

export async function searchPlugins(
  uuid: string,
  params: {
    query: string;
    source: string;
    platform: string;
    mc_version: string;
    category: string;
    sort: string;
    limit?: number;
    offset?: number;
  },
): Promise<SearchResult> {
  const { data } = await axiosInstance.get<SearchResult>(`/api/client/servers/${uuid}/plugins/search`, { params });
  return data;
}

export async function getProjectDetails(uuid: string, source: PluginSource, id: string): Promise<PluginDetails> {
  const { data } = await axiosInstance.get<PluginDetails>(`/api/client/servers/${uuid}/plugins/project`, {
    params: { source, id },
  });
  return data;
}

export async function getProjectVersions(
  uuid: string,
  source: PluginSource,
  id: string,
  platform?: string | null,
  mcVersion?: string | null,
): Promise<{ versions: PluginVersion[]; recommended_version_id: string | null }> {
  const { data } = await axiosInstance.get<{ versions: PluginVersion[]; recommended_version_id: string | null }>(
    `/api/client/servers/${uuid}/plugins/versions`,
    {
      params: {
        source,
        id,
        platform: platform || undefined,
        mc_version: mcVersion || undefined,
      },
    },
  );
  return data;
}

export async function getInstalledPlugins(
  uuid: string,
  identify = false,
): Promise<{ plugins: InstalledPlugin[]; updates_count: number }> {
  const { data } = await axiosInstance.get<{ plugins: InstalledPlugin[]; updates_count: number }>(
    `/api/client/servers/${uuid}/plugins/installed`,
    { params: identify ? { identify: true } : undefined },
  );
  return data;
}

export async function installPlugin(
  uuid: string,
  payload: {
    source: PluginSource;
    project_id: string;
    version_id?: string | null;
    replace_filename?: string | null;
    dependencies?: { source: PluginSource; project_id: string; version_id?: string | null }[];
  },
): Promise<{
  filename: string;
  version_number: string;
  project_name: string;
  installed_dependencies: string[];
}> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/install`, payload);
  return data;
}

export async function installPluginFromUrl(
  uuid: string,
  payload: { url: string; filename?: string; name?: string },
): Promise<{ filename: string; project_name: string }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/install-url`, payload);
  return data;
}

export async function checkPluginUpdates(uuid: string): Promise<{ updates_found: number }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/check-updates`);
  return data;
}

export async function updatePlugin(
  uuid: string,
  filename: string,
): Promise<{ filename: string; version_number: string | null }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/update`, { filename });
  return data;
}

export async function updateAllPlugins(uuid: string): Promise<{ updated: string[]; failed: string[] }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/update-all`);
  return data;
}

export async function togglePlugins(uuid: string, filenames: string[], enabled: boolean): Promise<{ toggled: number }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/toggle`, { filenames, enabled });
  return data;
}

export async function pinPlugin(uuid: string, filename: string, pinned: boolean): Promise<{ pinned: boolean }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/pin`, { filename, pinned });
  return data;
}

export async function removePlugins(
  uuid: string,
  filenames: string[],
  deleteConfigFolders: string[],
): Promise<{ removed: number }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/remove`, {
    filenames,
    delete_config_folders: deleteConfigFolders,
  });
  return data;
}

export async function getPluginHistory(uuid: string, limit = 50): Promise<{ entries: HistoryEntry[] }> {
  const { data } = await axiosInstance.get<{ entries: HistoryEntry[] }>(
    `/api/client/servers/${uuid}/plugins/history`,
    { params: { limit } },
  );
  return data;
}

export async function rollbackPlugin(uuid: string, historyId: string): Promise<{ restored_filename: string }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/rollback`, {
    history_id: historyId,
  });
  return data;
}

export async function exportManifest(uuid: string): Promise<PluginManifest> {
  const { data } = await axiosInstance.get<PluginManifest>(`/api/client/servers/${uuid}/plugins/manifest`);
  return data;
}

export async function importManifest(
  uuid: string,
  manifest: PluginManifest,
): Promise<{ installed: string[]; skipped: string[]; failed: string[] }> {
  const { data } = await axiosInstance.post(`/api/client/servers/${uuid}/plugins/manifest`, manifest);
  return data;
}

export async function clearDirtyFlag(uuid: string): Promise<void> {
  await axiosInstance.post(`/api/client/servers/${uuid}/plugins/clear-dirty`);
}
