import {
  faCheck,
  faCube,
  faDownload,
  faExternalLinkAlt,
  faFilter,
  faLink,
  faSearch,
} from '@fortawesome/free-solid-svg-icons';
import {
  Alert,
  Avatar,
  Badge,
  Card,
  Group,
  Loader,
  Pagination,
  SimpleGrid,
  Stack,
  Text,
} from '@mantine/core';
import { useDebouncedValue } from '@mantine/hooks';
import { useEffect, useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Icon from '@/elements/data-display/Icon.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Collapse from '@/elements/layout/Collapse.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { getGameVersions, installPlugin, searchPlugins } from '../api/index.ts';
import {
  CATEGORY_OPTIONS,
  formatCount,
  FALLBACK_MC_VERSIONS,
  PLATFORM_OPTIONS,
  safeExternalUrl,
  sourceLabel,
} from '../lib/format.ts';
import type {
  InstalledPlugin,
  PluginSource,
  PluginSummary,
  ServerDetection,
  SourceError,
  SourcesConfig,
} from '../lib/types.ts';
import DirectUrlModal from './DirectUrlModal.tsx';

const PAGE_SIZE = 18;

interface Props {
  serverUuid: string;
  detection: ServerDetection | null;
  sources: SourcesConfig | null;
  installed: InstalledPlugin[];
  canInstall: boolean;
  onSelectPlugin: (
    source: PluginSource,
    id: string,
    installedMatch: InstalledPlugin | null,
    initialTab: 'description' | 'versions',
  ) => void;
  onInstalled: () => void;
}

export default function BrowseTab({
  serverUuid,
  detection,
  sources,
  installed,
  canInstall,
  onSelectPlugin,
  onInstalled,
}: Props) {
  const { addToast } = useToast();
  const [query, setQuery] = useState('');
  const [debouncedQuery] = useDebouncedValue(query, 350);
  const [source, setSource] = useState('all');
  const [platform, setPlatform] = useState<string>('auto');
  const [mcVersion, setMcVersion] = useState<string>('auto');
  const [gameVersions, setGameVersions] = useState<string[]>(FALLBACK_MC_VERSIONS);
  const [category, setCategory] = useState('all');
  const [sort, setSort] = useState('relevance');
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [items, setItems] = useState<PluginSummary[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [sourceErrors, setSourceErrors] = useState<SourceError[]>([]);
  const [loading, setLoading] = useState(false);
  const [installingKey, setInstallingKey] = useState<string | null>(null);
  const [showUrlModal, setShowUrlModal] = useState(false);

  const effectivePlatform = platform === 'auto' ? (detection?.effective_platform ?? 'any') : platform;
  const effectiveVersion = mcVersion === 'auto' ? (detection?.effective_mc_version ?? 'any') : mcVersion;

  const activeFilterCount = useMemo(() => {
    let count = 0;
    if (platform !== 'auto') count++;
    if (mcVersion !== 'auto') count++;
    if (category !== 'all') count++;
    if (sort !== 'relevance') count++;
    return count;
  }, [platform, mcVersion, category, sort]);

  const sourceOptions = useMemo(() => {
    const opts = [{ value: 'all', label: 'All Sources' }];
    if (!sources || sources.modrinth) opts.push({ value: 'modrinth', label: 'Modrinth' });
    if (!sources || sources.hangar) opts.push({ value: 'hangar', label: 'Hangar' });
    if (!sources || sources.spigot) opts.push({ value: 'spigot', label: 'SpigotMC' });
    if (sources?.curseforge) opts.push({ value: 'curseforge', label: 'CurseForge' });
    return opts;
  }, [sources]);

  const installedByProject = useMemo(() => {
    const map = new Map<string, InstalledPlugin>();
    for (const p of installed) {
      if (p.project_id) map.set(`${p.source}:${p.project_id}`, p);
      if (p.project_slug) map.set(`${p.source}:${p.project_slug}`, p);
    }
    return map;
  }, [installed]);

  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  const runSearch = async (targetPage: number) => {
    setLoading(true);
    try {
      const res = await searchPlugins(serverUuid, {
        query: debouncedQuery,
        source,
        platform: effectivePlatform,
        mc_version: effectiveVersion,
        category,
        sort,
        limit: PAGE_SIZE,
        offset: (targetPage - 1) * PAGE_SIZE,
      });
      setItems(res.items);
      setTotal(res.total);
      setSourceErrors(res.source_errors);
      setPage(targetPage);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    runSearch(1);
  }, [serverUuid, debouncedQuery, source, effectivePlatform, effectiveVersion, category, sort]);

  const handlePageChange = (nextPage: number) => {
    runSearch(nextPage);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const handleQuickInstall = async (plugin: PluginSummary, match: InstalledPlugin | null) => {
    const key = `${plugin.source}:${plugin.id}`;
    setInstallingKey(key);
    try {
      const res = await installPlugin(serverUuid, {
        source: plugin.source,
        project_id: plugin.id,
        replace_filename: match?.filename ?? null,
      });
      addToast(`Installed ${res.project_name} ${res.version_number}.`, 'success');
      onInstalled();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'warning');
      onSelectPlugin(plugin.source, plugin.id, match, 'versions');
    } finally {
      setInstallingKey(null);
    }
  };

  useEffect(() => {
    getGameVersions(serverUuid)
      .then((versions) => {
        if (versions.length > 0) setGameVersions(versions);
      })
      .catch((err) => addToast(httpErrorToHuman(err), 'warning'));
  }, [serverUuid]);

  const versionSelectData = useMemo(() => {
    const detected = detection?.effective_mc_version;
    const autoLabel = detected ? `Auto (${detected})` : 'Auto (Any)';
    const opts = [
      { value: 'auto', label: autoLabel },
      { value: 'any', label: 'Any Version' },
    ];
    if (detected && !gameVersions.includes(detected)) {
      opts.push({ value: detected, label: detected });
    }
    return [...opts, ...gameVersions.map((v) => ({ value: v, label: v }))];
  }, [detection, gameVersions]);

  const platformSelectData = useMemo(() => {
    const autoLabel = detection?.effective_platform
      ? `Auto (${detection.effective_platform.toUpperCase()})`
      : 'Auto (Any)';
    return [
      { value: 'auto', label: autoLabel },
      { value: 'any', label: 'Any Platform' },
      ...PLATFORM_OPTIONS,
    ];
  }, [detection]);

  return (
    <Stack gap='md'>
      {/* Clean primary search row */}
      <Stack gap='xs'>
        <Group gap='xs' wrap='wrap'>
          <TextInput
            style={{ flex: '1 1 220px' }}
            placeholder='Search plugins...'
            leftSection={<Icon icon={faSearch} />}
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
          <Select
            style={{ flex: '0 1 145px', minWidth: 125 }}
            data={sourceOptions}
            value={source}
            onChange={(v) => setSource(v ?? 'all')}
          />
          <Button
            variant='default'
            className={filtersOpen || activeFilterCount > 0 ? 'adi-pi-btn-neutral-active' : 'adi-pi-btn-neutral'}
            leftSection={<Icon icon={faFilter} />}
            rightSection={
              activeFilterCount > 0 ? (
                <Badge size='xs' circle className='adi-pi-badge-blue'>
                  {activeFilterCount}
                </Badge>
              ) : undefined
            }
            onClick={() => setFiltersOpen((o) => !o)}
          >
            Filters
          </Button>
          {sources?.direct_url && canInstall && (
            <Button
              variant='default'
              className='adi-pi-btn-neutral'
              leftSection={<Icon icon={faLink} />}
              onClick={() => setShowUrlModal(true)}
            >
              URL
            </Button>
          )}
        </Group>

        <Collapse expanded={filtersOpen}>
          <Card withBorder radius='md' p='sm' className='adi-pi-card'>
            <SimpleGrid cols={{ base: 1, xs: 2, md: 4 }} spacing='xs'>
              <Select
                label='Platform'
                size='xs'
                data={platformSelectData}
                value={platform}
                onChange={(v) => setPlatform(v ?? 'auto')}
              />
              <Select
                label='MC Version'
                searchable
                maxDropdownHeight={300}
                comboboxProps={{ withinPortal: true }}
                size='xs'
                data={versionSelectData}
                value={mcVersion}
                onChange={(v) => setMcVersion(v ?? 'auto')}
              />
              <Select
                label='Category'
                size='xs'
                data={CATEGORY_OPTIONS}
                value={category}
                onChange={(v) => setCategory(v ?? 'all')}
              />
              <Select
                label='Sort by'
                size='xs'
                data={[
                  { value: 'relevance', label: 'Relevance' },
                  { value: 'downloads', label: 'Downloads' },
                  { value: 'updated', label: 'Recently Updated' },
                  { value: 'newest', label: 'Newest' },
                ]}
                value={sort}
                onChange={(v) => setSort(v ?? 'relevance')}
              />
            </SimpleGrid>
            {activeFilterCount > 0 && (
              <Group justify='flex-end' mt='xs'>
                <Button
                  size='xs'
                  variant='subtle'
                  color='gray'
                  onClick={() => {
                    setPlatform('auto');
                    setMcVersion('auto');
                    setCategory('all');
                    setSort('relevance');
                  }}
                >
                  Reset Filters
                </Button>
              </Group>
            )}
          </Card>
        </Collapse>
      </Stack>

      {sourceErrors.length > 0 && (
        <Group gap='xs' wrap='wrap'>
          {sourceErrors.map((err) => (
            <Badge key={err.source} className='adi-pi-tag' size='sm' title={err.message}>
              {sourceLabel(err.source)} unavailable
            </Badge>
          ))}
        </Group>
      )}

      {loading && items.length === 0 ? (
        <Group justify='center' py='xl'>
          <Loader />
        </Group>
      ) : items.length === 0 ? (
        <Alert color='gray' variant='light'>
          No plugins matched your search filters. Try clearing filters or searching another term.
        </Alert>
      ) : (
        <>
          <SimpleGrid cols={{ base: 1, sm: 2, lg: 3 }} spacing='sm' style={{ opacity: loading ? 0.65 : 1 }}>
            {items.map((plugin) => {
              const key = `${plugin.source}:${plugin.id}`;
              const match =
                installedByProject.get(key) ??
                installedByProject.get(`${plugin.source}:${plugin.slug}`) ??
                null;
              const hasUpdate = Boolean(match && match.update_available && !match.pinned);
              const externalUrl = safeExternalUrl(plugin.project_url);

              return (
                <Card
                  key={key}
                  withBorder
                  radius='md'
                  p='sm'
                  className='adi-pi-card adi-pi-card-clickable'
                  onClick={() => onSelectPlugin(plugin.source, plugin.id, match, 'description')}
                >
                  <Stack gap='xs' justify='space-between' h='100%'>
                    <div>
                      <Group align='center' gap='sm' wrap='nowrap'>
                        <Avatar src={plugin.icon_url ?? undefined} size={40} radius='md'>
                          <Icon icon={faCube} />
                        </Avatar>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <Text size='sm' fw={600} truncate>
                            {plugin.name}
                          </Text>
                          <Group gap={5} mt={3} wrap='wrap'>
                            <Badge size='xs' className='adi-pi-tag'>
                              {sourceLabel(plugin.source)}
                            </Badge>
                            {match && !hasUpdate && (
                              <Badge size='xs' className='adi-pi-badge-green'>
                                Installed
                              </Badge>
                            )}
                            {hasUpdate && (
                              <Badge size='xs' className='adi-pi-badge-teal'>
                                Update available
                              </Badge>
                            )}
                            {plugin.is_premium && (
                              <Badge size='xs' className='adi-pi-badge-orange'>
                                {plugin.price ?? 'Premium'}
                              </Badge>
                            )}
                            {plugin.is_external && !plugin.is_premium && (
                              <Badge size='xs' className='adi-pi-tag'>
                                External
                              </Badge>
                            )}
                          </Group>
                        </div>
                      </Group>

                      <Text size='xs' c='dimmed' mt='xs' className='adi-pi-clamp-2' mih={34}>
                        {plugin.summary || 'No description provided.'}
                      </Text>
                    </div>

                    <div>
                      <Group justify='space-between' mb='xs' wrap='nowrap'>
                        <Text size='xs' c='dimmed' truncate>
                          {plugin.author}
                        </Text>
                        <Group gap={4} wrap='nowrap' style={{ flexShrink: 0 }}>
                          <Icon
                            icon={faDownload}
                            style={{ fontSize: 11, opacity: 0.7 }}
                          />
                          <Text size='xs' c='dimmed'>
                            {formatCount(plugin.downloads)}
                          </Text>
                        </Group>
                      </Group>

                      <Group gap='xs' grow onClick={(e) => e.stopPropagation()}>
                        {plugin.is_external || plugin.is_premium ? (
                          externalUrl ? (
                            <a href={externalUrl} target='_blank' rel='noreferrer noopener'>
                              <Button
                                size='xs'
                                variant='default'
                                className='adi-pi-btn-neutral'
                                leftSection={<Icon icon={faExternalLinkAlt} />}
                              >
                                Open
                              </Button>
                            </a>
                          ) : null
                        ) : match && !hasUpdate ? (
                          <Button
                            size='xs'
                            variant='default'
                            className='adi-pi-btn-neutral'
                            disabled
                            leftSection={<Icon icon={faCheck} />}
                          >
                            Installed
                          </Button>
                        ) : (
                          <Button
                            size='xs'
                            className={hasUpdate ? 'adi-pi-btn-update' : undefined}
                            variant='filled'
                            disabled={!canInstall}
                            loading={installingKey === key}
                            leftSection={<Icon icon={faDownload} />}
                            onClick={() => handleQuickInstall(plugin, match)}
                          >
                            {hasUpdate ? 'Update' : 'Install'}
                          </Button>
                        )}
                        <Button
                          size='xs'
                          variant='default'
                          className='adi-pi-btn-neutral'
                          onClick={() => onSelectPlugin(plugin.source, plugin.id, match, 'versions')}
                        >
                          Versions
                        </Button>
                      </Group>
                    </div>
                  </Stack>
                </Card>
              );
            })}
          </SimpleGrid>

          {totalPages > 1 && (
            <Group justify='center' mt='sm'>
              <Pagination
                total={totalPages}
                value={page}
                onChange={handlePageChange}
                size='sm'
                withEdges
              />
            </Group>
          )}
        </>
      )}

      {showUrlModal && (
        <DirectUrlModal
          serverUuid={serverUuid}
          onClose={() => setShowUrlModal(false)}
          onInstalled={onInstalled}
        />
      )}
    </Stack>
  );
}
