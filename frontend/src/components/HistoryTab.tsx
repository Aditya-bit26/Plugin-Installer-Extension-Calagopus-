import { faRotateLeft } from '@fortawesome/free-solid-svg-icons';
import { Alert, Badge, Box, Card, Group, Stack, Table, Text } from '@mantine/core';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Icon from '@/elements/data-display/Icon.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { rollbackPlugin } from '../api/index.ts';
import { sourceLabel } from '../lib/format.ts';
import type { HistoryEntry } from '../lib/types.ts';

interface Props {
  serverUuid: string;
  entries: HistoryEntry[];
  canUpdate: boolean;
  onRolledBack: () => Promise<void>;
}

function actionBadgeClass(action: string): string {
  switch (action) {
    case 'install':
    case 'enable':
      return 'adi-pi-badge-green';
    case 'update':
      return 'adi-pi-badge-teal';
    case 'rollback':
      return 'adi-pi-badge-blue';
    case 'remove':
      return 'adi-pi-badge-red';
    case 'disable':
      return 'adi-pi-badge-orange';
    default:
      return 'adi-pi-badge-gray';
  }
}

export default function HistoryTab({ serverUuid, entries, canUpdate, onRolledBack }: Props) {
  const { addToast } = useToast();
  const [busyId, setBusyId] = useState<string | null>(null);

  const handleRollback = async (entry: HistoryEntry) => {
    setBusyId(entry.id);
    try {
      const res = await rollbackPlugin(serverUuid, entry.id);
      addToast(`Rolled back ${entry.project_name} (${res.restored_filename}).`, 'success');
      await onRolledBack();
    } catch (err) {
      addToast(httpErrorToHuman(err), 'error');
    } finally {
      setBusyId(null);
    }
  };

  if (entries.length === 0) {
    return (
      <Alert color='gray' variant='light'>
        No plugin changes recorded yet.
      </Alert>
    );
  }

  return (
    <Stack gap='sm'>
      {/* Mobile card list */}
      <Stack gap='xs' hiddenFrom='sm'>
        {entries.map((e) => (
          <Card key={e.id} withBorder radius='md' p='sm' className='adi-pi-card'>
            <Stack gap={6}>
              <Group justify='space-between' wrap='nowrap'>
                <Group gap={6} wrap='wrap'>
                  <Badge size='xs' className={actionBadgeClass(e.action)}>
                    {e.action}
                  </Badge>
                  <Badge size='xs' className='adi-pi-tag'>
                    {sourceLabel(e.source)}
                  </Badge>
                </Group>
                <Text size='xs' c='dimmed' style={{ flexShrink: 0 }}>
                  {new Date(e.created_at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                </Text>
              </Group>
              <div>
                <Text size='sm' fw={600} truncate>
                  {e.project_name}
                </Text>
                <Text size='xs' c='dimmed' truncate>
                  {e.filename}
                </Text>
              </div>
              {(e.previous_version_number || e.new_version_number) && (
                <Text size='xs'>
                  {e.previous_version_number && e.new_version_number
                    ? `${e.previous_version_number} → ${e.new_version_number}`
                    : e.new_version_number ?? e.previous_version_number}
                </Text>
              )}
              {e.can_rollback && canUpdate && (
                <Group justify='space-between' mt={2}>
                  <Text size='xs' c='dimmed'>
                    {new Date(e.created_at).toLocaleDateString()}
                  </Text>
                  <Button
                    size='xs'
                    className='adi-pi-btn-blue'
                    leftSection={<Icon icon={faRotateLeft} />}
                    loading={busyId === e.id}
                    onClick={() => handleRollback(e)}
                  >
                    Rollback
                  </Button>
                </Group>
              )}
            </Stack>
          </Card>
        ))}
      </Stack>

      {/* Desktop table */}
      <Box visibleFrom='sm'>
        <Table striped highlightOnHover verticalSpacing='xs'>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>When</Table.Th>
              <Table.Th>Action</Table.Th>
              <Table.Th>Plugin</Table.Th>
              <Table.Th>Source</Table.Th>
              <Table.Th>Version Change</Table.Th>
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {entries.map((e) => (
              <Table.Tr key={e.id}>
                <Table.Td>
                  <Text size='xs' c='dimmed'>
                    {new Date(e.created_at).toLocaleString()}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Badge size='xs' className={actionBadgeClass(e.action)}>
                    {e.action}
                  </Badge>
                </Table.Td>
                <Table.Td>
                  <Text size='xs' fw={600}>
                    {e.project_name}
                  </Text>
                  <Text size='xs' c='dimmed'>
                    {e.filename}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Badge size='xs' className='adi-pi-tag'>
                    {sourceLabel(e.source)}
                  </Badge>
                </Table.Td>
                <Table.Td>
                  <Text size='xs'>
                    {e.previous_version_number && e.new_version_number
                      ? `${e.previous_version_number} → ${e.new_version_number}`
                      : e.new_version_number ?? e.previous_version_number ?? '—'}
                  </Text>
                </Table.Td>
                <Table.Td align='right'>
                  {e.can_rollback && canUpdate && (
                    <Group justify='flex-end'>
                      <Button
                        size='xs'
                        className='adi-pi-btn-blue'
                        leftSection={<Icon icon={faRotateLeft} />}
                        loading={busyId === e.id}
                        onClick={() => handleRollback(e)}
                      >
                        Rollback
                      </Button>
                    </Group>
                  )}
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Box>
    </Stack>
  );
}
