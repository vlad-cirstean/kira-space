<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { useHostLink } from './queries';

// `banner` sits over a host task's agent or run while its host link is down (the agent keeps
// running in the host; output replays when the link is back). `pane` sits on the git and file
// panes of a host task: they read the desktop's copy, not the host's.
const props = defineProps<{ hostId?: string; kind: 'banner' | 'pane' }>();
const { host, down } = useHostLink(() => props.hostId);
</script>

<template>
  <Alert
    v-if="kind === 'banner' && host && down"
    variant="warn"
    strip
    class="shrink-0"
    :data-host-state="host.state"
    data-testid="host-offline-banner"
  >
    <AlertDescription>{{
      t(
        host.state === 'offline'
          ? 'space.hosts.banner.offline.hint'
          : 'space.hosts.banner.reconnecting.hint',
        { name: host.name },
      )
    }}</AlertDescription>
  </Alert>
  <Alert
    v-else-if="kind === 'pane' && hostId"
    variant="info"
    strip
    class="shrink-0"
    data-testid="host-pane-notice"
  >
    <AlertDescription>{{
      t(down ? 'space.hosts.pane.offline.hint' : 'space.hosts.pane.notice.hint', {
        name: host?.name ?? t('space.hosts.location.unknown.label'),
      })
    }}</AlertDescription>
  </Alert>
</template>
