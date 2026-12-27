import { Group, Stack, Text, Textarea } from '@mantine/core';
import { useEffect, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { exportManifest, importManifest } from '../api/index.ts';
import type { PluginManifest } from '../lib/types.ts';

interface Props {
  serverUuid: string;
  mode: 'export' | 'import';
  onClose: () => void;
  onImported: () => void;
}

export default function ManifestModal({ serverUuid, mode, onClose, onImported }: Props) {
  const { addToast } = useToast();
  const [text, setText] = useState('');
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (mode === 'export') {
      setLoading(true);
      exportManifest(serverUuid)
        .then((manifest) => setText(JSON.stringify(manifest, null, 2)))
        .catch((err) => addToast(httpErrorToHuman(err), 'error'))
        .finally(() => setLoading(false));
    }
  }, [serverUuid, mode]);

  const handleCopy = () => {
    navigator.clipboard.writeText(text).then(() => addToast('Manifest copied to clipboard.', 'success'));
  };

  const handleDownload = () => {
    const blob = new Blob([text], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `plugins-manifest-${serverUuid.slice(0, 8)}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleImport = async () => {
    let parsed: PluginManifest;
    try {
      parsed = JSON.parse(text) as PluginManifest;
      if (!Array.isArray(parsed.plugins)) {
        throw new Error('Missing plugins array.');
      }
    } catch {
      addToast('Invalid manifest JSON.', 'error');
      return;
    }

    setLoading(true);
    try {
      const res = await importManifest(serverUuid, parsed);
      addToast(
        `Imported ${res.installed.length} plugins` +
          (res.skipped.length ? `, skipped ${res.skipped.length}` : '') +
          (res.failed.length ? `, failed ${res.failed.length}` : '') +
          '.',
        res.failed.length > 0 ? 'warning' : 'success',
      );
      onImported();
      onClose();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  return (
    <Modal
      opened
      onClose={onClose}
      size='lg'
      title={mode === 'export' ? 'Export Plugin Manifest' : 'Import Plugin Manifest'}
    >
      <Stack>
        <Text size='xs' c='dimmed'>
          {mode === 'export'
            ? 'Copy or download this JSON list to clone your plugin setup onto another server.'
            : 'Paste a previously exported plugin manifest JSON to automatically install compatible versions.'}
        </Text>
        <Textarea
          autosize
          minRows={10}
          maxRows={18}
          value={text}
          readOnly={mode === 'export'}
          onChange={(e) => setText(e.currentTarget.value)}
          styles={{ input: { fontFamily: 'monospace', fontSize: 12 } }}
          placeholder='{"format_version": 1, "plugins": [...]}'
        />
        <Group justify='flex-end'>
          <Button variant='default' onClick={onClose}>
            Close
          </Button>
          {mode === 'export' ? (
            <>
              <Button variant='light' onClick={handleCopy} disabled={!text}>
                Copy JSON
              </Button>
              <Button onClick={handleDownload} disabled={!text}>
                Download .json
              </Button>
            </>
          ) : (
            <Button loading={loading} disabled={!text.trim()} onClick={handleImport}>
              Import & Install
            </Button>
          )}
        </Group>
      </Stack>
    </Modal>
  );
}
