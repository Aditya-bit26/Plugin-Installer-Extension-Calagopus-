import {
  faArrowUp,
  faCube,
  faDownload,
  faEllipsisV,
  faFileImport,
  faFolderOpen,
  faLock,
  faLockOpen,
  faMagnifyingGlass,
  faPowerOff,
  faRefresh,
  faSearch,
  faTrash,
  faUpload,
} from '@fortawesome/free-solid-svg-icons';
import {
  ActionIcon,
  Alert,
  Avatar,
  Badge,
  Box,
  Card,
  Checkbox,
  Group,
  Menu,
  Paper,
  Stack,
  Table,
  Text,
  Tooltip,
} from '@mantine/core';
import { useMemo, useState } from 'react';
import { useNavigate } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Icon from '@/elements/data-display/Icon.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import {
  checkPluginUpdates,
  pinPlugin,
  removePlugins,
  togglePlugins,
  updateAllPlugins,
  updatePlugin,
} from '../api/index.ts';
import { formatBytes, sourceLabel } from '../lib/format.ts';
import type { InstalledPlugin, PluginSource, ServerDetection } from '../lib/types.ts';
import ManifestModal from './ManifestModal.tsx';

interface Props {
  serverUuid: string;
  detection: ServerDetection | null;
  plugins: InstalledPlugin[];
  canInstall: boolean;
  canUpdate: boolean;
  canDelete: boolean;
  onRefresh: (identify?: boolean) => Promise<void>;
  onOpenVersions: (
    source: PluginSource,
    projectId: string,
    installedMatch: InstalledPlugin,
    initialTab: 'description' | 'versions',
  ) => void;
}

export default function InstalledTab({
  serverUuid,
  detection,
  plugins,
  canInstall,
  canUpdate,
  canDelete,
  onRefresh,
  onOpenVersions,
}: Props) {
  const { addToast } = useToast();
  const navigate = useNavigate();
  const [filter, setFilter] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [removeTarget, setRemoveTarget] = useState<InstalledPlugin | null>(null);
  const [deleteConfig, setDeleteConfig] = useState(false);
  const [manifestMode, setManifestMode] = useState<'export' | 'import' | null>(null);

  const isFoliaServer = detection?.effective_platform?.toLowerCase() === 'folia';
  const targetDir = detection?.target_dir ?? '/plugins';

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return plugins;
    return plugins.filter(
      (p) =>
        p.project_name.toLowerCase().includes(q) ||
        p.filename.toLowerCase().includes(q) ||
        p.source.toLowerCase().includes(q),
    );
  }, [plugins, filter]);

  const updatableCount = useMemo(
    () => plugins.filter((p) => p.update_available && !p.pinned && p.latest_download_url).length,
    [plugins],
  );

  const toggleSelect = (filename: string) => {
    setSelected((prev) => (prev.includes(filename) ? prev.filter((f) => f !== filename) : [...prev, filename]));
  };

  const toggleSelectAll = () => {
    if (selected.length === filtered.length) {
      setSelected([]);
    } else {
      setSelected(filtered.map((p) => p.filename));
    }
  };

  const handleCheckUpdates = async () => {
    setBusy('check');
    try {
      const res = await checkPluginUpdates(serverUuid);
      addToast(
        res.updates_found > 0
          ? `Found ${res.updates_found} compatible update${res.updates_found === 1 ? '' : 's'}.`
          : 'All tracked plugins are up to date.',
        res.updates_found > 0 ? 'info' : 'success',
      );
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleIdentify = async () => {
    setBusy('identify');
    try {
      await onRefresh(true);
      addToast('Scanned JAR hashes against Modrinth, Hangar, and CurseForge.', 'success');
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleUpdateAll = async () => {
    setBusy('update-all');
    try {
      const res = await updateAllPlugins(serverUuid);
      addToast(
        `Updated ${res.updated.length}` + (res.failed.length > 0 ? `, ${res.failed.length} failed.` : '.'),
        res.failed.length > 0 ? 'warning' : 'success',
      );
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleUpdateOne = async (plugin: InstalledPlugin) => {
    setBusy(`update:${plugin.filename}`);
    try {
      const res = await updatePlugin(serverUuid, plugin.filename);
      addToast(`Updated ${plugin.project_name} to ${res.version_number ?? res.filename}.`, 'success');
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleToggle = async (filenames: string[], enabled: boolean) => {
    setBusy('toggle');
    try {
      const res = await togglePlugins(serverUuid, filenames, enabled);
      addToast(`${enabled ? 'Enabled' : 'Disabled'} ${res.toggled} item(s).`, 'success');
      setSelected([]);
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handlePin = async (plugin: InstalledPlugin) => {
    setBusy(`pin:${plugin.filename}`);
    try {
      await pinPlugin(serverUuid, plugin.filename, !plugin.pinned);
      addToast(`${!plugin.pinned ? 'Pinned' : 'Unpinned'} ${plugin.project_name}.`, 'info');
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleRemoveConfirmed = async () => {
    if (!removeTarget) return;
    setBusy('remove');
    try {
      const folders =
        deleteConfig && removeTarget.config_folder_name ? [removeTarget.config_folder_name] : [];
      await removePlugins(serverUuid, [removeTarget.filename], folders);
      addToast(`Deleted ${removeTarget.project_name}.`, 'success');
      setRemoveTarget(null);
      setDeleteConfig(false);
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  const handleBulkRemove = async () => {
    setBusy('bulk-remove');
    try {
      const res = await removePlugins(serverUuid, selected, []);
      addToast(`Deleted ${res.removed} item(s).`, 'success');
      setSelected([]);
      await onRefresh(false);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusy(null);
    }
  };

  // First 3 buttons (Versions, Config, Pin) are neutral; only Disable/Enable and Delete carry color
  const renderActions = (plugin: InstalledPlugin, compact = false) => (
    <Group gap={6} justify={compact ? 'flex-start' : 'flex-end'} wrap='wrap'>
      {plugin.update_available && !plugin.pinned && plugin.latest_download_url && canUpdate && (
        <Button
          size='xs'
          className='adi-pi-btn-update'
          loading={busy === `update:${plugin.filename}`}
          leftSection={<Icon icon={faArrowUp} />}
          onClick={() => handleUpdateOne(plugin)}
        >
          Update
        </Button>
      )}
      {plugin.project_id && plugin.source !== 'unknown' && plugin.source !== 'url' && (
        <Tooltip label='Switch version / details'>
          <ActionIcon
            variant='default'
            className='adi-pi-btn-neutral'
            onClick={() => onOpenVersions(plugin.source, plugin.project_id!, plugin, 'versions')}
          >
            <Icon icon={faDownload} />
          </ActionIcon>
        </Tooltip>
      )}
      {plugin.config_folder_exists && plugin.config_folder_name && (
        <Tooltip label='Open config folder'>
          <ActionIcon
            variant='default'
            className='adi-pi-btn-neutral'
            onClick={() =>
              navigate(
                `/server/${serverUuid}/files?directory=${encodeURIComponent(`${targetDir}/${plugin.config_folder_name}`)}`,
              )
            }
          >
            <Icon icon={faFolderOpen} />
          </ActionIcon>
        </Tooltip>
      )}
      {canUpdate && (
        <>
          <Tooltip label={plugin.pinned ? 'Unpin version' : 'Pin version (skip Update All)'}>
            <ActionIcon
              variant='default'
              className='adi-pi-btn-neutral'
              onClick={() => handlePin(plugin)}
            >
              <Icon icon={plugin.pinned ? faLock : faLockOpen} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={plugin.enabled ? 'Disable' : 'Enable'}>
            <ActionIcon
              className={plugin.enabled ? 'adi-pi-btn-disable' : 'adi-pi-btn-enable'}
              onClick={() => handleToggle([plugin.filename], !plugin.enabled)}
            >
              <Icon icon={faPowerOff} />
            </ActionIcon>
          </Tooltip>
        </>
      )}
      {canDelete && (
        <Tooltip label='Delete'>
          <ActionIcon
            className='adi-pi-btn-delete'
            onClick={() => {
              setRemoveTarget(plugin);
              setDeleteConfig(false);
            }}
          >
            <Icon icon={faTrash} />
          </ActionIcon>
        </Tooltip>
      )}
    </Group>
  );

  return (
    <Stack gap='md'>
      <Group gap='xs' wrap='wrap'>
        <TextInput
          style={{ flex: '1 1 200px' }}
          placeholder='Filter installed plugins...'
          leftSection={<Icon icon={faSearch} />}
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
        {canUpdate && (
          <Button
            size='sm'
            variant='default'
            className='adi-pi-btn-neutral'
            loading={busy === 'check'}
            leftSection={<Icon icon={faRefresh} />}
            onClick={handleCheckUpdates}
          >
            Check Updates
          </Button>
        )}
        {updatableCount > 0 && canUpdate && (
          <Button
            size='sm'
            className='adi-pi-btn-update'
            loading={busy === 'update-all'}
            leftSection={<Icon icon={faArrowUp} />}
            onClick={handleUpdateAll}
          >
            Update All ({updatableCount})
          </Button>
        )}
        <Menu shadow='md' width={190} position='bottom-end'>
          <Menu.Target>
            <ActionIcon size='lg' variant='default' className='adi-pi-btn-neutral' aria-label='More actions'>
              <Icon icon={faEllipsisV} />
            </ActionIcon>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item leftSection={<Icon icon={faMagnifyingGlass} />} onClick={handleIdentify}>
              Identify JARs
            </Menu.Item>
            <Menu.Item leftSection={<Icon icon={faUpload} />} onClick={() => setManifestMode('export')}>
              Export List
            </Menu.Item>
            {canInstall && (
              <Menu.Item leftSection={<Icon icon={faFileImport} />} onClick={() => setManifestMode('import')}>
                Import List
              </Menu.Item>
            )}
          </Menu.Dropdown>
        </Menu>
      </Group>

      {selected.length > 0 && (
        <Paper withBorder p='xs' radius='md' className='adi-pi-card'>
          <Group justify='space-between' wrap='wrap' gap='xs'>
            <Text size='sm' fw={500}>
              {selected.length} selected
            </Text>
            <Group gap='xs' wrap='wrap'>
              {canUpdate && (
                <>
                  <Button
                    size='xs'
                    className='adi-pi-btn-enable'
                    onClick={() => handleToggle(selected, true)}
                    loading={busy === 'toggle'}
                  >
                    Enable
                  </Button>
                  <Button
                    size='xs'
                    className='adi-pi-btn-disable'
                    onClick={() => handleToggle(selected, false)}
                    loading={busy === 'toggle'}
                  >
                    Disable
                  </Button>
                </>
              )}
              {canDelete && (
                <Button
                  size='xs'
                  className='adi-pi-btn-delete'
                  onClick={handleBulkRemove}
                  loading={busy === 'bulk-remove'}
                >
                  Delete
                </Button>
              )}
            </Group>
          </Group>
        </Paper>
      )}

      {filtered.length === 0 ? (
        <Alert color='gray' variant='light'>
          No JARs found in {targetDir}. Use the Browse tab to install plugins.
        </Alert>
      ) : (
        <>
          {/* Mobile card list */}
          <Stack gap='xs' hiddenFrom='sm'>
            {filtered.map((plugin) => (
              <Card
                key={plugin.filename}
                withBorder
                radius='md'
                p='sm'
                className='adi-pi-card'
                style={{ opacity: plugin.enabled ? 1 : 0.72 }}
              >
                <Stack gap='xs'>
                  <Group gap='sm' wrap='nowrap' align='flex-start'>
                    <Checkbox
                      mt={4}
                      checked={selected.includes(plugin.filename)}
                      onChange={() => toggleSelect(plugin.filename)}
                    />
                    <Avatar src={plugin.icon_url ?? undefined} size={36} radius='sm'>
                      <Icon icon={faCube} />
                    </Avatar>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <Text size='sm' fw={600} truncate>
                        {plugin.project_name}
                      </Text>
                      <Text size='xs' c='dimmed' truncate>
                        {plugin.filename} · {formatBytes(plugin.file_size)}
                      </Text>
                      <Group gap={5} mt={6} wrap='wrap'>
                        <Badge size='xs' className='adi-pi-tag'>
                          {sourceLabel(plugin.source)}
                        </Badge>
                        {plugin.version_number && (
                          <Badge size='xs' className='adi-pi-tag'>
                            {plugin.version_number}
                          </Badge>
                        )}
                        {plugin.pinned && (
                          <Badge size='xs' className='adi-pi-tag'>
                            Pinned
                          </Badge>
                        )}
                        {isFoliaServer && plugin.plugin_meta.folia_supported && (
                          <Badge size='xs' className='adi-pi-tag'>
                            Folia
                          </Badge>
                        )}
                        {!plugin.enabled ? (
                          <Badge size='xs' className='adi-pi-badge-orange'>
                            Disabled
                          </Badge>
                        ) : plugin.update_available && !plugin.pinned ? (
                          <Badge size='xs' className='adi-pi-badge-teal'>
                            Update: {plugin.latest_version_number}
                          </Badge>
                        ) : (
                          <Badge size='xs' className='adi-pi-badge-green'>
                            Active
                          </Badge>
                        )}
                      </Group>
                    </div>
                  </Group>
                  {renderActions(plugin, true)}
                </Stack>
              </Card>
            ))}
          </Stack>

          {/* Desktop table */}
          <Box visibleFrom='sm'>
            <Table striped highlightOnHover verticalSpacing='sm'>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th w={36}>
                    <Checkbox
                      checked={selected.length === filtered.length && filtered.length > 0}
                      indeterminate={selected.length > 0 && selected.length < filtered.length}
                      onChange={toggleSelectAll}
                    />
                  </Table.Th>
                  <Table.Th>Plugin</Table.Th>
                  <Table.Th>Source</Table.Th>
                  <Table.Th>Version</Table.Th>
                  <Table.Th>Status</Table.Th>
                  <Table.Th style={{ textAlign: 'right' }}>Actions</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {filtered.map((plugin) => (
                  <Table.Tr key={plugin.filename} style={{ opacity: plugin.enabled ? 1 : 0.68 }}>
                    <Table.Td>
                      <Checkbox
                        checked={selected.includes(plugin.filename)}
                        onChange={() => toggleSelect(plugin.filename)}
                      />
                    </Table.Td>
                    <Table.Td>
                      <Group gap='sm' wrap='nowrap'>
                        <Avatar src={plugin.icon_url ?? undefined} size={32} radius='sm'>
                          <Icon icon={faCube} />
                        </Avatar>
                        <div style={{ minWidth: 0 }}>
                          <Group gap={6}>
                            <Text size='sm' fw={600} truncate>
                              {plugin.project_name}
                            </Text>
                            {plugin.pinned && (
                              <Badge size='xs' className='adi-pi-tag'>
                                Pinned
                              </Badge>
                            )}
                            {isFoliaServer && plugin.plugin_meta.folia_supported && (
                              <Badge size='xs' className='adi-pi-tag'>
                                Folia
                              </Badge>
                            )}
                          </Group>
                          <Text size='xs' c='dimmed' truncate>
                            {plugin.filename} · {formatBytes(plugin.file_size)}
                          </Text>
                        </div>
                      </Group>
                    </Table.Td>
                    <Table.Td>
                      <Badge size='xs' className='adi-pi-tag'>
                        {sourceLabel(plugin.source)}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Text size='xs'>{plugin.version_number ?? '—'}</Text>
                      {plugin.update_available && plugin.latest_version_number && (
                        <Text size='xs' c='teal' fw={600}>
                          → {plugin.latest_version_number}
                        </Text>
                      )}
                    </Table.Td>
                    <Table.Td>
                      {!plugin.enabled ? (
                        <Badge size='xs' className='adi-pi-badge-orange'>
                          Disabled
                        </Badge>
                      ) : plugin.update_available && !plugin.pinned ? (
                        <Badge size='xs' className='adi-pi-badge-teal'>
                          Update Ready
                        </Badge>
                      ) : (
                        <Badge size='xs' className='adi-pi-badge-green'>
                          Active
                        </Badge>
                      )}
                    </Table.Td>
                    <Table.Td>{renderActions(plugin, false)}</Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Box>
        </>
      )}

      {removeTarget && (
        <Modal opened onClose={() => setRemoveTarget(null)} title={`Delete ${removeTarget.project_name}?`}>
          <Stack>
            <Text size='sm'>
              This will permanently delete <b>{targetDir}/{removeTarget.filename}</b>.
            </Text>
            {removeTarget.config_folder_exists && removeTarget.config_folder_name && (
              <Checkbox
                checked={deleteConfig}
                onChange={(e) => setDeleteConfig(e.currentTarget.checked)}
                label={`Also delete configuration folder (${targetDir}/${removeTarget.config_folder_name})`}
              />
            )}
            <Group justify='flex-end' mt='sm'>
              <Button variant='default' className='adi-pi-btn-neutral' onClick={() => setRemoveTarget(null)}>
                Cancel
              </Button>
              <Button color='red' loading={busy === 'remove'} onClick={handleRemoveConfirmed}>
                Delete
              </Button>
            </Group>
          </Stack>
        </Modal>
      )}

      {manifestMode && (
        <ManifestModal
          serverUuid={serverUuid}
          mode={manifestMode}
          onClose={() => setManifestMode(null)}
          onImported={() => onRefresh(false)}
        />
      )}
    </Stack>
  );
}
