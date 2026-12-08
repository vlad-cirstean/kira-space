<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { hostLinkDown } from './hostState';
import { useHostOf } from './queries';

// Shown over a host task's agent or run while its host link is down. The agent keeps running in
// the host; output replays when the link is back.
const props = defineProps<{ hostId?: string }>();

const host = useHostOf(() => props.hostId);
const down = computed(() => (host.value && hostLinkDown(host.value.state) ? host.value : null));
</script>

<template>
  <Alert
    v-if="down"
    variant="warn"
    strip
    class="shrink-0"
    :data-host-state="down.state"
    data-testid="host-offline-banner"
  >
    <AlertDescription>{{
      t(
        down.state === 'offline'
          ? 'space.hosts.banner.offline.hint'
          : 'space.hosts.banner.reconnecting.hint',
        { name: down.name },
      )
    }}</AlertDescription>
  </Alert>
</template>
