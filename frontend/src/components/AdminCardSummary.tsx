import { Badge, Group, Text } from '@mantine/core';
import { useEffect, useState } from 'react';
import { getAdminStatus } from '../api/index.ts';
import type { AdminStatus } from '../lib/types.ts';

export default function AdminCardSummary() {
  const [status, setStatus] = useState<AdminStatus | null>(null);

  useEffect(() => {
    getAdminStatus()
      .then(setStatus)
      .catch(() => {});
  }, []);

  if (!status) {
    return null;
  }

  return (
    <Group gap={6} mt={4} wrap='wrap'>
      <Badge size='xs' color='blue' variant='light'>
        {status.enabled_sources.length} sources
      </Badge>
      <Badge size='xs' color='teal' variant='light'>
        {status.tracked_plugins} plugins
      </Badge>
      {status.pending_updates > 0 && (
        <Badge size='xs' color='orange' variant='light'>
          {status.pending_updates} updates
        </Badge>
      )}
      {!status.curseforge_configured && (
        <Text size='xs' c='dimmed'>
          CF key unset
        </Text>
      )}
    </Group>
  );
}
