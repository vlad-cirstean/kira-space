<script setup lang="ts">
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { useHostOps } from './queries';

// Routed git ops of one branch of a host task that did not finish: a blocked one carries git's
// reason; a replayed one waited in the host's queue while the desktop was away.
const props = defineProps<{ hostId?: string; codeRepoId: string; branch: string }>();

const ops = useHostOps(() => props.hostId);
const rows = computed(() =>
  (ops.data.value ?? []).filter(
    (o) => o.repoId === props.codeRepoId && o.branch === props.branch && o.state !== 'done',
  ),
);
</script>

<template>
  <ul v-if="rows.length" class="m-0 flex list-none flex-col gap-1 p-0" data-testid="host-ops">
    <li
      v-for="o in rows"
      :key="`${o.createdMs}-${o.opId}`"
      class="flex flex-wrap items-center gap-x-2 text-kira-sm"
      :data-run-state="o.state"
      data-testid="host-op"
    >
      <span class="font-medium">{{
        t('space.hosts.ops.row.label', { op: o.op, branch: o.branch })
      }}</span>
      <Badge v-if="o.replayed" variant="default" data-testid="host-op-queued">{{
        t('space.hosts.ops.queued.label')
      }}</Badge>
      <Badge v-if="o.state === 'running'" variant="default">{{
        t('common.state.running.status')
      }}</Badge>
      <span v-if="o.reason" class="min-w-0 basis-full text-error" data-testid="host-op-reason">{{
        o.reason
      }}</span>
    </li>
  </ul>
</template>
