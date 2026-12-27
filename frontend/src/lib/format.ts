import type { PluginSource, ReleaseChannel } from './types.ts';

export function formatCount(num: number): string {
  if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`;
  if (num >= 1_000) return `${(num / 1_000).toFixed(1)}K`;
  return String(num);
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function sourceLabel(source: PluginSource): string {
  switch (source) {
    case 'modrinth':
      return 'Modrinth';
    case 'curseforge':
      return 'CurseForge';
    case 'hangar':
      return 'Hangar';
    case 'spigot':
      return 'SpigotMC';
    case 'url':
      return 'Direct URL';
    default:
      return 'Manual / Unknown';
  }
}

export function sourceColor(source: PluginSource): string {
  switch (source) {
    case 'modrinth':
      return 'green';
    case 'curseforge':
      return 'orange';
    case 'hangar':
      return 'blue';
    case 'spigot':
      return 'yellow';
    case 'url':
      return 'grape';
    default:
      return 'dark';
  }
}

export function channelColor(channel: ReleaseChannel): string {
  switch (channel) {
    case 'release':
      return 'green';
    case 'beta':
      return 'yellow';
    case 'alpha':
      return 'red';
  }
}

export function safeExternalUrl(url: string | null | undefined): string | undefined {
  if (!url) return undefined;
  try {
    const parsed = new URL(url);
    if (parsed.protocol === 'https:' || parsed.protocol === 'http:') {
      return parsed.toString();
    }
  } catch {
    return undefined;
  }
  return undefined;
}

export const PLATFORM_OPTIONS = [
  { value: 'paper', label: 'Paper' },
  { value: 'purpur', label: 'Purpur' },
  { value: 'pufferfish', label: 'Pufferfish' },
  { value: 'leaves', label: 'Leaves' },
  { value: 'folia', label: 'Folia' },
  { value: 'spigot', label: 'Spigot' },
  { value: 'bukkit', label: 'CraftBukkit' },
  { value: 'velocity', label: 'Velocity' },
  { value: 'waterfall', label: 'Waterfall' },
  { value: 'bungeecord', label: 'BungeeCord' },
  { value: 'arclight', label: 'Arclight' },
  { value: 'mohist', label: 'Mohist' },
];

// Used only if the live version list cannot be loaded.
export const FALLBACK_MC_VERSIONS = [
  '1.21.11',
  '1.21.10',
  '1.21.9',
  '1.21.8',
  '1.21.7',
  '1.21.6',
  '1.21.5',
  '1.21.4',
  '1.21.3',
  '1.21.2',
  '1.21.1',
  '1.21',
  '1.20.6',
  '1.20.5',
  '1.20.4',
  '1.20.3',
  '1.20.2',
  '1.20.1',
  '1.20',
  '1.19.4',
  '1.19.3',
  '1.19.2',
  '1.19.1',
  '1.19',
  '1.18.2',
  '1.18.1',
  '1.18',
  '1.17.1',
  '1.17',
  '1.16.5',
  '1.16.4',
  '1.16.3',
  '1.16.2',
  '1.16.1',
  '1.15.2',
  '1.15.1',
  '1.15',
  '1.14.4',
  '1.13.2',
  '1.12.2',
  '1.12.1',
  '1.12',
  '1.11.2',
  '1.10.2',
  '1.9.4',
  '1.8.9',
  '1.8.8',
  '1.8',
  '1.7.10',
];

export const CATEGORY_OPTIONS = [
  { value: 'all', label: 'All Categories' },
  { value: 'management', label: 'Management' },
  { value: 'utility', label: 'Utility' },
  { value: 'economy', label: 'Economy' },
  { value: 'worldgen', label: 'World Generation' },
  { value: 'minigame', label: 'Minigames' },
  { value: 'optimization', label: 'Optimization' },
  { value: 'game-mechanics', label: 'Game Mechanics' },
  { value: 'library', label: 'Library' },
  { value: 'social', label: 'Social / Chat' },
  { value: 'storage', label: 'Storage' },
];
