import { Group, Stack, Text } from '@mantine/core';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { installPluginFromUrl } from '../api/index.ts';

interface Props {
  serverUuid: string;
  onClose: () => void;
  onInstalled: () => void;
}

export default function DirectUrlModal({ serverUuid, onClose, onInstalled }: Props) {
  const { addToast } = useToast();
  const [url, setUrl] = useState('');
  const [filename, setFilename] = useState('');
  const [name, setName] = useState('');
  const [loading, setLoading] = useState(false);

  const handleSubmit = async () => {
    if (!url.trim().startsWith('https://')) {
      addToast('Only HTTPS URLs are allowed.', 'error');
      return;
    }
    setLoading(true);
    try {
      const res = await installPluginFromUrl(serverUuid, {
        url: url.trim(),
        filename: filename.trim() || undefined,
        name: name.trim() || undefined,
      });
      addToast(`Installed ${res.filename} from URL.`, 'success');
      onInstalled();
      onClose();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  return (
    <Modal opened onClose={onClose} title='Install Plugin from HTTPS URL'>
      <Stack>
        <Text size='xs' c='dimmed'>
          Downloads a verified JAR archive directly into /plugins/. Private IPs and non-HTTPS URLs are blocked.
        </Text>
        <TextInput
          label='HTTPS Download URL'
          placeholder='https://example.com/MyPlugin-1.0.0.jar'
          value={url}
          onChange={(e) => setUrl(e.currentTarget.value)}
          required
        />
        <TextInput
          label='Filename (optional)'
          placeholder='MyPlugin-1.0.0.jar'
          value={filename}
          onChange={(e) => setFilename(e.currentTarget.value)}
        />
        <TextInput
          label='Display Name (optional)'
          placeholder='MyPlugin'
          value={name}
          onChange={(e) => setName(e.currentTarget.value)}
        />
        <Group justify='flex-end' mt='sm'>
          <Button variant='default' onClick={onClose}>
            Cancel
          </Button>
          <Button loading={loading} disabled={!url.trim()} onClick={handleSubmit}>
            Download & Install
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
