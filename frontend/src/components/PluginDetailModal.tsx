import {
  faCheck,
  faCube,
  faDownload,
  faExternalLinkAlt,
  faShieldHalved,
} from '@fortawesome/free-solid-svg-icons';
import {
  Alert,
  Avatar,
  Badge,
  Checkbox,
  Divider,
  Group,
  Loader,
  ScrollArea,
  Stack,
  Switch,
  Table,
  Tabs,
  Text,
  Title,
} from '@mantine/core';
import { useEffect, useMemo, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import rehypeRaw from 'rehype-raw';
import rehypeSanitize from 'rehype-sanitize';
import remarkGfm from 'remark-gfm';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Icon from '@/elements/data-display/Icon.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { getProjectDetails, getProjectVersions, installPlugin } from '../api/index.ts';
import {
  channelColor,
  formatBytes,
  formatCount,
  safeExternalUrl,
  sourceColor,
  sourceLabel,
} from '../lib/format.ts';
import type {
  InstalledPlugin,
  PluginDependency,
  PluginDetails,
  PluginSource,
  PluginVersion,
  ServerDetection,
} from '../lib/types.ts';

interface Props {
  serverUuid: string;
  source: PluginSource;
  projectId: string;
  detection: ServerDetection | null;
  installedMatch: InstalledPlugin | null;
  canInstall: boolean;
  initialTab?: 'description' | 'versions';
  onClose: () => void;
  onInstalled: () => void;
}

export default function PluginDetailModal({
  serverUuid,
  source,
  projectId,
  detection,
  installedMatch,
  canInstall,
  initialTab = 'description',
  onClose,
  onInstalled,
}: Props) {
  const { addToast } = useToast();
  const [details, setDetails] = useState<PluginDetails | null>(null);
  const [versions, setVersions] = useState<PluginVersion[]>([]);
  const [recommendedId, setRecommendedId] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [installingId, setInstallingId] = useState<string | null>(null);
  const [onlyCompatible, setOnlyCompatible] = useState(false);
  const [selectedDeps, setSelectedDeps] = useState<Record<string, boolean>>({});
  const [activeTab, setActiveTab] = useState<string | null>(initialTab);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    Promise.all([
      getProjectDetails(serverUuid, source, projectId),
      getProjectVersions(
        serverUuid,
        source,
        projectId,
        detection?.effective_platform,
        detection?.effective_mc_version,
      ),
    ])
      .then(([det, verRes]) => {
        if (cancelled) return;
        setDetails(det);
        setVersions(verRes.versions);
        setRecommendedId(verRes.recommended_version_id);

        const rec = verRes.versions.find((v) => v.id === verRes.recommended_version_id) ?? verRes.versions[0];
        if (rec) {
          const initial: Record<string, boolean> = {};
          for (const dep of rec.dependencies) {
            if (dep.dependency_type === 'required') {
              initial[`${dep.source}:${dep.project_id}`] = true;
            }
          }
          setSelectedDeps(initial);
        }
      })
      .catch((err) => {
        if (!cancelled) addToast(httpErrorToHuman(err), 'error');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [serverUuid, source, projectId]);

  const displayedVersions = useMemo(
    () => (onlyCompatible ? versions.filter((v) => v.compatible) : versions),
    [versions, onlyCompatible],
  );

  const recommendedVersion = useMemo(
    () => versions.find((v) => v.id === recommendedId) ?? null,
    [versions, recommendedId],
  );

  const requiredDeps: PluginDependency[] = useMemo(() => {
    if (!recommendedVersion) return [];
    return recommendedVersion.dependencies.filter((d) => d.dependency_type === 'required');
  }, [recommendedVersion]);

  const handleInstall = async (ver: PluginVersion) => {
    setInstallingId(ver.id);
    try {
      const deps = ver.dependencies
        .filter((d) => d.dependency_type === 'required' && selectedDeps[`${d.source}:${d.project_id}`])
        .map((d) => ({
          source: d.source,
          project_id: d.project_id,
          version_id: d.version_id,
        }));

      const res = await installPlugin(serverUuid, {
        source,
        project_id: projectId,
        version_id: ver.id,
        replace_filename: installedMatch?.filename ?? null,
        dependencies: deps,
      });

      const depSuffix =
        res.installed_dependencies.length > 0
          ? ` (+${res.installed_dependencies.length} dependencies)`
          : '';
      addToast(`Installed ${res.project_name} ${res.version_number}${depSuffix}.`, 'success');
      onInstalled();
      onClose();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setInstallingId(null);
    }
  };

  return (
    <Modal
      opened
      onClose={onClose}
      size='xl'
      title={
        details ? (
          <Group gap='sm'>
            <Avatar src={details.icon_url ?? undefined} size={36} radius='sm'>
              <Icon icon={faCube} />
            </Avatar>
            <div>
              <Group gap='xs'>
                <Title order={4}>{details.name}</Title>
                <Badge size='xs' color={sourceColor(details.source)} variant='light'>
                  {sourceLabel(details.source)}
                </Badge>
              </Group>
              <Text size='xs' c='dimmed'>
                by {details.author} · {formatCount(details.downloads)} downloads
                {details.license ? ` · ${details.license}` : ''}
              </Text>
            </div>
          </Group>
        ) : (
          'Loading plugin...'
        )
      }
    >
      {loading ? (
        <Group justify='center' py='xl'>
          <Loader />
        </Group>
      ) : details ? (
        <Stack gap='md'>
          <Text size='sm'>{details.summary}</Text>

          <Group gap='xs' wrap='wrap'>
            {safeExternalUrl(details.project_url) && (
              <a href={safeExternalUrl(details.project_url)} target='_blank' rel='noreferrer noopener'>
                <Button
                  size='xs'
                  className='adi-pi-btn-blue'
                  leftSection={<Icon icon={faExternalLinkAlt} />}
                >
                  Open on {sourceLabel(details.source)}
                </Button>
              </a>
            )}
            {safeExternalUrl(details.source_url) && (
              <a href={safeExternalUrl(details.source_url)} target='_blank' rel='noreferrer noopener'>
                <Button
                  size='xs'
                  variant='default'
                  className='adi-pi-btn-neutral'
                  leftSection={<Icon icon={faExternalLinkAlt} />}
                >
                  Source Code
                </Button>
              </a>
            )}
            {safeExternalUrl(details.wiki_url) && (
              <a href={safeExternalUrl(details.wiki_url)} target='_blank' rel='noreferrer noopener'>
                <Button
                  size='xs'
                  variant='default'
                  className='adi-pi-btn-neutral'
                  leftSection={<Icon icon={faExternalLinkAlt} />}
                >
                  Wiki
                </Button>
              </a>
            )}
            {installedMatch && (
              <Badge className='adi-pi-badge-teal' leftSection={<Icon icon={faCheck} />}>
                Installed: {installedMatch.version_number ?? installedMatch.filename}
              </Badge>
            )}
          </Group>

          {requiredDeps.length > 0 && canInstall && (
            <Alert color='blue' variant='light' icon={<Icon icon={faShieldHalved} />} title='Required Dependencies'>
              <Stack gap={4}>
                {requiredDeps.map((dep) => {
                  const key = `${dep.source}:${dep.project_id}`;
                  return (
                    <Checkbox
                      key={key}
                      size='xs'
                      checked={Boolean(selectedDeps[key])}
                      onChange={(e) =>
                        setSelectedDeps((prev) => ({
                          ...prev,
                          [key]: e.currentTarget.checked,
                        }))
                      }
                      label={`Auto-install ${dep.name ?? dep.project_id} (${sourceLabel(dep.source)})`}
                    />
                  );
                })}
              </Stack>
            </Alert>
          )}

          {recommendedVersion && !recommendedVersion.external_only && canInstall && (
            <Group justify='space-between' p='xs' style={{ border: '1px solid var(--mantine-color-default-border)', borderRadius: 6 }}>
              <div>
                <Group gap='xs'>
                  <Text size='sm' fw={600}>
                    Recommended for{' '}
                    {detection?.effective_platform?.toUpperCase() ?? 'Server'}{' '}
                    {detection?.effective_mc_version ?? ''}
                  </Text>
                  <Badge size='xs' className='adi-pi-badge-green'>
                    {recommendedVersion.version_number}
                  </Badge>
                </Group>
                <Text size='xs' c='dimmed'>
                  {recommendedVersion.filename}
                  {recommendedVersion.file_size ? ` · ${formatBytes(recommendedVersion.file_size)}` : ''}
                </Text>
              </div>
              <Button
                size='xs'
                leftSection={<Icon icon={faDownload} />}
                loading={installingId === recommendedVersion.id}
                onClick={() => handleInstall(recommendedVersion)}
              >
                {installedMatch ? 'Switch / Update' : 'Install Recommended'}
              </Button>
            </Group>
          )}

          <Tabs value={activeTab} onChange={setActiveTab}>
            <Tabs.List>
              <Tabs.Tab value='versions'>All Versions ({versions.length})</Tabs.Tab>
              <Tabs.Tab value='description'>Description</Tabs.Tab>
            </Tabs.List>

            <Tabs.Panel value='versions' pt='sm'>
              <Stack gap='xs'>
                <Group justify='space-between'>
                  <Text size='xs' c='dimmed'>
                    Showing {displayedVersions.length} of {versions.length} versions. Install any version manually.
                  </Text>
                  <Switch
                    size='xs'
                    label='Compatible only'
                    checked={onlyCompatible}
                    onChange={(e) => setOnlyCompatible(e.currentTarget.checked)}
                  />
                </Group>

                <ScrollArea h={340}>
                  <Table striped highlightOnHover verticalSpacing='xs'>
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Version</Table.Th>
                        <Table.Th>Channel</Table.Th>
                        <Table.Th>MC Versions</Table.Th>
                        <Table.Th>Size</Table.Th>
                        <Table.Th />
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {displayedVersions.map((ver) => (
                        <Table.Tr key={ver.id}>
                          <Table.Td>
                            <Group gap={6}>
                              <Text size='xs' fw={600}>
                                {ver.version_number}
                              </Text>
                              {ver.id === recommendedId && (
                                <Badge size='xs' className='adi-pi-badge-green'>
                                  Best Match
                                </Badge>
                              )}
                              {ver.compatible && ver.id !== recommendedId && (
                                <Badge size='xs' className='adi-pi-badge-teal'>
                                  Compatible
                                </Badge>
                              )}
                            </Group>
                            <Text size='xs' c='dimmed' lineClamp={1}>
                              {ver.filename}
                            </Text>
                          </Table.Td>
                          <Table.Td>
                            <Badge
                              size='xs'
                              className={
                                channelColor(ver.channel) === 'green'
                                  ? 'adi-pi-badge-green'
                                  : channelColor(ver.channel) === 'yellow'
                                    ? 'adi-pi-badge-yellow'
                                    : channelColor(ver.channel) === 'red'
                                      ? 'adi-pi-badge-red'
                                      : 'adi-pi-badge-gray'
                              }
                            >
                              {ver.channel}
                            </Badge>
                          </Table.Td>
                          <Table.Td>
                            <Text size='xs' c='dimmed' lineClamp={1}>
                              {ver.game_versions.length > 0
                                ? ver.game_versions.slice(0, 4).join(', ') +
                                  (ver.game_versions.length > 4 ? ` +${ver.game_versions.length - 4}` : '')
                                : 'Unspecified'}
                            </Text>
                          </Table.Td>
                          <Table.Td>
                            <Text size='xs' c='dimmed'>
                              {ver.file_size ? formatBytes(ver.file_size) : '—'}
                            </Text>
                          </Table.Td>
                          <Table.Td align='right'>
                            {ver.external_only ? (
                              safeExternalUrl(ver.download_url ?? details.project_url) ? (
                                <a href={safeExternalUrl(ver.download_url ?? details.project_url)} target='_blank' rel='noreferrer noopener'>
                                  <Button
                                    size='xs'
                                    variant='default'
                                    className='adi-pi-btn-neutral'
                                    leftSection={<Icon icon={faExternalLinkAlt} />}
                                  >
                                    External
                                  </Button>
                                </a>
                              ) : null
                            ) : (
                              <Button
                                size='xs'
                                variant={ver.id === recommendedId ? 'filled' : 'default'}
                                className={ver.id === recommendedId ? undefined : 'adi-pi-btn-neutral'}
                                disabled={!canInstall || !ver.download_url}
                                loading={installingId === ver.id}
                                onClick={() => handleInstall(ver)}
                              >
                                Install
                              </Button>
                            )}
                          </Table.Td>
                        </Table.Tr>
                      ))}
                    </Table.Tbody>
                  </Table>
                </ScrollArea>
              </Stack>
            </Tabs.Panel>

            <Tabs.Panel value='description' pt='sm'>
              <Divider mb='xs' />
              <ScrollArea h={340}>
                <div className='adi-pi-markdown'>
                  <ReactMarkdown
                    remarkPlugins={[remarkGfm]}
                    rehypePlugins={details.body_is_html ? [rehypeRaw, rehypeSanitize] : [rehypeSanitize]}
                  >
                    {details.body || details.summary}
                  </ReactMarkdown>
                </div>
              </ScrollArea>
            </Tabs.Panel>
          </Tabs>
        </Stack>
      ) : (
        <Text c='dimmed'>Could not load plugin details.</Text>
      )}
    </Modal>
  );
}
