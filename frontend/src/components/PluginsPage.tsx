import {
  faClockRotateLeft,
  faPlug,
  faRefresh,
  faRotateRight,
  faSearch,
  faSliders,
} from '@fortawesome/free-solid-svg-icons';
import { Alert, Badge, Group, Stack, Tabs, Text } from '@mantine/core';
import { useCallback, useEffect, useState } from 'react';
import { axiosInstance, httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Icon from '@/elements/data-display/Icon.tsx';
import { useQuickActions } from '@/plugins/quick-actions/useQuickActions.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { useServerStore } from '@/stores/server.ts';
import {
  checkPluginUpdates,
  clearDirtyFlag,
  detectServer,
  getInstalledPlugins,
  getPluginHistory,
  getSources,
} from '../api/index.ts';
import type {
  HistoryEntry,
  InstalledPlugin,
  PluginSource,
  ServerDetection,
  SourcesConfig,
} from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import BrowseTab from './BrowseTab.tsx';
import HistoryTab from './HistoryTab.tsx';
import InstalledTab from './InstalledTab.tsx';
import OverrideModal from './OverrideModal.tsx';
import PluginDetailModal from './PluginDetailModal.tsx';

export default function PluginsPage() {
  const { t: tExt } = useExtTranslations();
  const { addToast } = useToast();
  const server = useServerStore((state) => state.server);
  const canInstall = useServerCan('plugins.install', false);
  const canUpdate = useServerCan('plugins.update', false);
  const canDelete = useServerCan('plugins.delete', false);
  const canRestart = useServerCan('control.restart', false);

  const [activeTab, setActiveTab] = useState<string | null>('browse');
  const [detection, setDetection] = useState<ServerDetection | null>(null);
  const [sources, setSources] = useState<SourcesConfig | null>(null);
  const [installed, setInstalled] = useState<InstalledPlugin[]>([]);
  const [updatesCount, setUpdatesCount] = useState(0);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [detecting, setDetecting] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const [showOverride, setShowOverride] = useState(false);
  const [detailTarget, setDetailTarget] = useState<{
    source: PluginSource;
    id: string;
    installedMatch: InstalledPlugin | null;
    initialTab: 'description' | 'versions';
  } | null>(null);

  const loadDetection = useCallback(
    async (refresh = false) => {
      setDetecting(true);
      try {
        const d = await detectServer(server.uuid, refresh);
        setDetection(d);
      } catch (err) {
        addToast(httpErrorToHuman(err), 'error');
      } finally {
        setDetecting(false);
      }
    },
    [server.uuid],
  );

  const loadInstalled = useCallback(
    async (identify = false) => {
      try {
        const res = await getInstalledPlugins(server.uuid, identify);
        setInstalled(res.plugins);
        setUpdatesCount(res.updates_count);
      } catch (err) {
        addToast(httpErrorToHuman(err), 'error');
      }
    },
    [server.uuid],
  );

  const loadHistory = useCallback(async () => {
    try {
      const res = await getPluginHistory(server.uuid, 50);
      setHistory(res.entries);
    } catch {
      // non-fatal
    }
  }, [server.uuid]);

  const refreshAll = useCallback(
    async (identify = false) => {
      await Promise.all([loadDetection(false), loadInstalled(identify), loadHistory()]);
    },
    [loadDetection, loadInstalled, loadHistory],
  );

  useEffect(() => {
    getSources(server.uuid)
      .then(setSources)
      .catch(() => {});
    refreshAll(false);
  }, [server.uuid]);

  useQuickActions([
    {
      id: 'dev.adi.plugininstaller.browse',
      category: 'navigation',
      label: () => tExt('pages.server.plugins.quickAction.browse', {}),
      keywords: ['plugins', 'modrinth', 'curseforge', 'hangar', 'spigot', 'install'],
      icon: faPlug,
      scopes: ['server'],
      permission: 'plugins.read',
      perform: () => setActiveTab('browse'),
    },
    {
      id: 'dev.adi.plugininstaller.check-updates',
      category: 'navigation',
      label: () => tExt('pages.server.plugins.quickAction.checkUpdates', {}),
      keywords: ['plugins', 'update', 'check'],
      icon: faRefresh,
      scopes: ['server'],
      permission: 'plugins.update',
      perform: () => {
        setActiveTab('installed');
        checkPluginUpdates(server.uuid)
          .then((r) => {
            addToast(`Found ${r.updates_found} update(s).`, 'info');
            return loadInstalled(false);
          })
          .catch((err) => addToast(httpErrorToHuman(err), 'error'));
      },
    },
  ]);

  const handleRestart = async () => {
    setRestarting(true);
    try {
      await axiosInstance.post(`/api/client/servers/${server.uuid}/power`, { action: 'restart' });
      await clearDirtyFlag(server.uuid);
      setDetection((prev) => (prev ? { ...prev, dirty_since_restart: false } : prev));
      addToast('Server restart signal sent.', 'success');
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setRestarting(false);
    }
  };

  const handleDismissDirty = async () => {
    try {
      await clearDirtyFlag(server.uuid);
      setDetection((prev) => (prev ? { ...prev, dirty_since_restart: false } : prev));
    } catch {
      // ignore
    }
  };

  const hasOverride = Boolean(detection?.override_platform || detection?.override_mc_version);

  return (
    <ServerContentContainer
      title={tExt('pages.server.plugins.title', {})}
      subtitle={tExt('pages.server.plugins.subtitle', {})}
    >
      <Stack gap='md'>
        {/* Compact responsive server environment bar */}
        <Group justify='space-between' gap='xs' wrap='wrap'>
          <Group gap='xs' wrap='wrap'>
            <Badge
              size='md'
              className='adi-pi-tag'
            >
              {hasOverride ? 'Override' : 'Detected'}:{' '}
              {detection?.effective_platform ? detection.effective_platform.toUpperCase() : 'Unknown'}{' '}
              {detection?.effective_mc_version ?? ''}
            </Badge>
            {updatesCount > 0 && (
              <Badge size='sm' className='adi-pi-badge-teal'>
                {updatesCount} update{updatesCount === 1 ? '' : 's'}
              </Badge>
            )}
          </Group>
          <Group gap='xs'>
            <Button
              size='xs'
              variant='default'
              className='adi-pi-btn-neutral'
              loading={detecting}
              leftSection={<Icon icon={faRefresh} />}
              onClick={() => loadDetection(true)}
            >
              Re-detect
            </Button>
            {canUpdate && detection && (
              <Button
                size='xs'
                variant='default'
                className='adi-pi-btn-neutral'
                leftSection={<Icon icon={faSliders} />}
                onClick={() => setShowOverride(true)}
              >
                Change
              </Button>
            )}
          </Group>
        </Group>

        {detection?.dirty_since_restart && (
          <Alert color='blue' variant='light' icon={<Icon icon={faRotateRight} />}>
            <Group justify='space-between' wrap='wrap' gap='xs'>
              <Text size='sm'>{tExt('pages.server.plugins.banner.restartRequired', {})}</Text>
              <Group gap='xs'>
                <Button size='xs' variant='subtle' onClick={handleDismissDirty}>
                  Dismiss
                </Button>
                {canRestart && (
                  <Button
                    size='xs'
                    loading={restarting}
                    leftSection={<Icon icon={faRotateRight} />}
                    onClick={handleRestart}
                  >
                    Restart Server
                  </Button>
                )}
              </Group>
            </Group>
          </Alert>
        )}

        <Tabs value={activeTab} onChange={setActiveTab}>
          <Tabs.List grow>
            <Tabs.Tab value='browse' leftSection={<Icon icon={faSearch} />}>
              {tExt('pages.server.plugins.tabs.browse', {})}
            </Tabs.Tab>
            <Tabs.Tab value='installed' leftSection={<Icon icon={faPlug} />}>
              {tExt('pages.server.plugins.tabs.installed', {})}
            </Tabs.Tab>
            <Tabs.Tab value='history' leftSection={<Icon icon={faClockRotateLeft} />}>
              {tExt('pages.server.plugins.tabs.history', {})}
            </Tabs.Tab>
          </Tabs.List>

          <Tabs.Panel value='browse' pt='md'>
            <BrowseTab
              serverUuid={server.uuid}
              detection={detection}
              sources={sources}
              installed={installed}
              canInstall={canInstall}
              onSelectPlugin={(source, id, installedMatch, initialTab) =>
                setDetailTarget({ source, id, installedMatch, initialTab })
              }
              onInstalled={() => refreshAll(false)}
            />
          </Tabs.Panel>

          <Tabs.Panel value='installed' pt='md'>
            <InstalledTab
              serverUuid={server.uuid}
              detection={detection}
              plugins={installed}
              canInstall={canInstall}
              canUpdate={canUpdate}
              canDelete={canDelete}
              onRefresh={async (identify) => {
                await loadInstalled(identify);
                await loadHistory();
                await loadDetection(false);
              }}
              onOpenVersions={(source, projectId, installedMatch, initialTab) =>
                setDetailTarget({ source, id: projectId, installedMatch, initialTab })
              }
            />
          </Tabs.Panel>

          <Tabs.Panel value='history' pt='md'>
            <HistoryTab
              serverUuid={server.uuid}
              entries={history}
              canUpdate={canUpdate}
              onRolledBack={() => refreshAll(false)}
            />
          </Tabs.Panel>
        </Tabs>
      </Stack>

      {detailTarget && (
        <PluginDetailModal
          serverUuid={server.uuid}
          source={detailTarget.source}
          projectId={detailTarget.id}
          detection={detection}
          installedMatch={detailTarget.installedMatch}
          canInstall={canInstall}
          initialTab={detailTarget.initialTab}
          onClose={() => setDetailTarget(null)}
          onInstalled={() => refreshAll(false)}
        />
      )}

      {showOverride && detection && (
        <OverrideModal
          serverUuid={server.uuid}
          detection={detection}
          onClose={() => setShowOverride(false)}
          onSaved={(next) => setDetection(next)}
        />
      )}
    </ServerContentContainer>
  );
}
