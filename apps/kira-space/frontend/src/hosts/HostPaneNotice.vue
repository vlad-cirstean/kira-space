<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { hostLinkDown } from './hostState';
import { useHostOf } from './queries';

// On the git and file panes of a host task: they read the desktop's copy, not the host's.
const props = defineProps<{ hostId?: string }>();

const host = useHostOf(() => props.hostId);
const offline = computed(() => !!host.value && hostLinkDown(host.value.state));
</script>

<template>
  <Alert v-if="hostId" variant="info" strip class="shrink-0" data-testid="host-pane-notice">
    <AlertDescription>{{
      t(offline ? 'space.hosts.pane.offline.hint' : 'space.hosts.pane.notice.hint', {
        name: host?.name ?? t('space.hosts.location.unknown.label'),
      })
    }}</AlertDescription>
  </Alert>
</template>
