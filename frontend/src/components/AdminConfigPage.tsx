import { faPlug } from '@fortawesome/free-solid-svg-icons';
import { Badge, Divider, Group, SimpleGrid, Stack, Text, Textarea } from '@mantine/core';
import { useEffect, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import PasswordInput from '@/elements/input/PasswordInput.tsx';
import Switch from '@/elements/input/Switch.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { getAdminSettings, getAdminStatus, updateAdminSettings } from '../api/index.ts';
import type { AdminSettings, AdminStatus } from '../lib/types.ts';

export default function AdminConfigPage() {
  const { addToast } = useToast();
  const [settings, setSettings] = useState<AdminSettings | null>(null);
  const [status, setStatus] = useState<AdminStatus | null>(null);
  const [cfKey, setCfKey] = useState('');
  const [extraHostsText, setExtraHostsText] = useState('');
  const [saving, setSaving] = useState(false);

  const load = async () => {
    try {
      const [s, st] = await Promise.all([getAdminSettings(), getAdminStatus()]);
      setSettings(s);
      setStatus(st);
      setExtraHostsText(s.allowed_extra_hosts.join('\n'));
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    }
  };

  useEffect(() => {
    load();
  }, []);

  if (!settings) {
    return (
      <TitleCard title='Plugin Installer Settings' icon={faPlug}>
        <Text size='sm' c='dimmed'>
          Loading settings...
        </Text>
      </TitleCard>
    );
  }

  const handleSave = async () => {
    setSaving(true);
    try {
      const hosts = extraHostsText
        .split('\n')
        .map((h) => h.trim())
        .filter(Boolean);
      const updated = await updateAdminSettings({
        curseforge_api_key: cfKey.trim() || undefined,
        enable_modrinth: settings.enable_modrinth,
        enable_curseforge: settings.enable_curseforge,
        enable_hangar: settings.enable_hangar,
        enable_spigot: settings.enable_spigot,
        enable_direct_url: settings.enable_direct_url,
        max_download_size_mb: settings.max_download_size_mb,
        background_update_checks: settings.background_update_checks,
        backup_before_update: settings.backup_before_update,
        allowed_extra_hosts: hosts,
      });
      setSettings(updated);
      setCfKey('');
      addToast('Plugin Installer settings saved.', 'success');
      const st = await getAdminStatus();
      setStatus(st);
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setSaving(false);
    }
  };

  const handleClearSecret = async (which: 'curseforge') => {
    setSaving(true);
    try {
      const updated = await updateAdminSettings(
        { clear_curseforge_api_key: true },
      );
      setSettings(updated);
      addToast(`CurseForge API key cleared.`, 'info');
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setSaving(false);
    }
  };

  return (
    <Stack gap='md'>
      {status && (
        <Group gap='sm'>
          <Badge size='lg' variant='light' color='blue'>
            {status.managed_servers} managed servers
          </Badge>
          <Badge size='lg' variant='light' color='teal'>
            {status.tracked_plugins} tracked plugins
          </Badge>
          <Badge size='lg' variant='light' color={status.pending_updates > 0 ? 'orange' : 'green'}>
            {status.pending_updates} pending updates
          </Badge>
        </Group>
      )}

      <TitleCard title='Plugin Installer Settings' icon={faPlug}>
        <Stack gap='md'>
          <Text size='sm' fw={600}>
            Enabled Plugin Sources
          </Text>
          <SimpleGrid cols={{ base: 1, sm: 2, md: 3 }} spacing='sm'>
            <Switch
              label='Modrinth'
              checked={settings.enable_modrinth}
              onChange={(e) => setSettings({ ...settings, enable_modrinth: e.currentTarget.checked })}
            />
            <Switch
              label='CurseForge (requires API key)'
              checked={settings.enable_curseforge}
              onChange={(e) => setSettings({ ...settings, enable_curseforge: e.currentTarget.checked })}
            />
            <Switch
              label='Hangar (PaperMC)'
              checked={settings.enable_hangar}
              onChange={(e) => setSettings({ ...settings, enable_hangar: e.currentTarget.checked })}
            />
            <Switch
              label='SpigotMC (via Spiget)'
              checked={settings.enable_spigot}
              onChange={(e) => setSettings({ ...settings, enable_spigot: e.currentTarget.checked })}
            />
            <Switch
              label='Direct HTTPS URL Installs'
              description='Allow users to download JARs from any public HTTPS URL.'
              checked={settings.enable_direct_url}
              onChange={(e) => setSettings({ ...settings, enable_direct_url: e.currentTarget.checked })}
            />
          </SimpleGrid>

          <Divider />

          <Text size='sm' fw={600}>
            API Credentials (stored encrypted in database)
          </Text>

          <Group align='flex-end' wrap='nowrap'>
            <PasswordInput
              style={{ flex: 1 }}
              label={
                <Group gap='xs'>
                  <span>CurseForge API Key</span>
                  <Badge size='xs' color={settings.curseforge_api_key_set ? 'green' : 'gray'} variant='light'>
                    {settings.curseforge_api_key_set ? 'Configured' : 'Not set'}
                  </Badge>
                </Group>
              }
              placeholder={settings.curseforge_api_key_set ? 'Leave blank to keep existing key' : '$2a$10$...'}
              value={cfKey}
              onChange={(e) => setCfKey(e.currentTarget.value)}
            />
            {settings.curseforge_api_key_set && (
              <Button variant='subtle' color='red' onClick={() => handleClearSecret('curseforge')}>
                Clear
              </Button>
            )}
          </Group>


          <Divider />

          <Text size='sm' fw={600}>
            Safety & Maintenance
          </Text>

          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing='sm'>
            <NumberInput
              label='Max Download Size (MB)'
              min={5}
              max={512}
              value={settings.max_download_size_mb}
              onChange={(v) => setSettings({ ...settings, max_download_size_mb: Number(v) || 100 })}
            />
            <Stack gap='xs' justify='center'>
              <Switch
                label='Keep local JAR backups before updating'
                description='Off by default to save disk space — rollbacks re-download the previous version from its source URL.'
                checked={settings.backup_before_update}
                onChange={(e) => setSettings({ ...settings, backup_before_update: e.currentTarget.checked })}
              />
              <Switch
                label='Scheduled background update checks'
                description='Checks active servers every 6 hours on the primary Panel instance.'
                checked={settings.background_update_checks}
                onChange={(e) => setSettings({ ...settings, background_update_checks: e.currentTarget.checked })}
              />
            </Stack>
          </SimpleGrid>

          <Textarea
            label='Extra Allowed Download Hosts (one per line, optional)'
            description='Supports exact hostnames or *.domain.com wildcards for plugin CDN allowlisting.'
            placeholder='ci.example.com'
            minRows={2}
            maxRows={6}
            autosize
            value={extraHostsText}
            onChange={(e) => setExtraHostsText(e.currentTarget.value)}
          />

          <Group justify='flex-end'>
            <Button loading={saving} onClick={handleSave}>
              Save Settings
            </Button>
          </Group>
        </Stack>
      </TitleCard>
    </Stack>
  );
}
