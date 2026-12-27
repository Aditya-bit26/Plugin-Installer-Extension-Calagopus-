import { Group, Stack, Text } from '@mantine/core';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { saveOverride } from '../api/index.ts';
import { PLATFORM_OPTIONS } from '../lib/format.ts';
import type { ServerDetection } from '../lib/types.ts';

interface Props {
  serverUuid: string;
  detection: ServerDetection;
  onClose: () => void;
  onSaved: (next: ServerDetection) => void;
}

export default function OverrideModal({ serverUuid, detection, onClose, onSaved }: Props) {
  const { addToast } = useToast();
  const [platform, setPlatform] = useState<string>(detection.override_platform ?? detection.detected_platform ?? '');
  const [mcVersion, setMcVersion] = useState<string>(
    detection.override_mc_version ?? detection.detected_mc_version ?? '',
  );
  const [saving, setSaving] = useState(false);

  const handleSave = async (clear: boolean) => {
    setSaving(true);
    try {
      const next = await saveOverride(
        serverUuid,
        clear ? null : platform || null,
        clear ? null : mcVersion.trim() || null,
      );
      addToast(clear ? 'Reverted to auto-detected environment.' : 'Server environment override saved.', 'success');
      onSaved(next);
      onClose();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal opened onClose={onClose} title='Override Server Environment'>
      <Stack>
        <Text size='xs' c='dimmed'>
          Auto-detected: {detection.detected_platform ?? 'Unknown'} {detection.detected_mc_version ?? ''}. Override if
          auto-detection is wrong or the server has not started yet.
        </Text>

        <Select
          label='Server Fork / Platform'
          placeholder='Select server software'
          data={PLATFORM_OPTIONS}
          value={platform || null}
          onChange={(v) => setPlatform(v ?? '')}
          clearable
        />

        <TextInput
          label='Minecraft Version'
          placeholder='e.g. 1.21.1'
          value={mcVersion}
          onChange={(e) => setMcVersion(e.currentTarget.value)}
        />

        <Group justify='space-between' mt='sm'>
          <Button variant='default' className='adi-pi-btn-neutral' loading={saving} onClick={() => handleSave(true)}>
            Use Auto-Detected
          </Button>
          <Group gap='xs'>
            <Button variant='default' onClick={onClose}>
              Cancel
            </Button>
            <Button loading={saving} onClick={() => handleSave(false)}>
              Save Override
            </Button>
          </Group>
        </Group>
      </Stack>
    </Modal>
  );
}
