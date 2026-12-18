<script setup lang="ts">
import AdeTaskStatus from '@ade/AdeTaskStatus.vue';
import AdeSandboxBadge from '@ade/sandbox/AdeSandboxBadge.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { PhoneTask } from '../state/usePhoneBoard';

// Status chip and kind badge: the row and the detail head show the same set.
defineProps<{ task: PhoneTask }>();
</script>

<template>
  <AdeTaskStatus :status="task.status" :waits="task.waits" :parked="task.task.kind === 'parked'" />
  <AdeSandboxBadge v-if="task.sandbox" :model="task.sandbox" />
  <Badge v-if="task.task.kind === 'review'" variant="info" data-testid="task-kind">{{
    t('space.ade.board.branchTag.review.label')
  }}</Badge>
  <Badge v-else-if="task.orchestrator" variant="info" data-testid="task-kind">{{
    t('space.ade.orchestrator.badge.label')
  }}</Badge>
</template>
