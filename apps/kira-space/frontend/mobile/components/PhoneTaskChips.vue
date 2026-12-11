<script setup lang="ts">
import AdeChip from '@ade/AdeChip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { PhoneTask } from '../state/usePhoneBoard';

// Status, blocked and kind badges: the row and the detail head show the same set.
defineProps<{ task: PhoneTask }>();
</script>

<template>
  <Badge v-if="task.task.kind === 'parked'" data-testid="task-status">{{
    t('space.ade.board.notMerging.label')
  }}</Badge>
  <AdeChip v-else :label="task.status.name" :color="task.status.color" data-testid="task-status" />
  <Badge v-if="task.blocked" variant="error" data-testid="plan-blocked">{{
    t('space.common.status.blocked.status')
  }}</Badge>
  <Badge v-if="task.task.kind === 'review'" variant="info" data-testid="task-kind">{{
    t('space.ade.board.branchTag.review.label')
  }}</Badge>
  <Badge v-else-if="task.task.kind === 'orchestrator'" variant="info" data-testid="task-kind">{{
    t('space.ade.orchestrator.badge.label')
  }}</Badge>
</template>
