<script setup lang="ts">
import AdeWaitChips from '@ade/AdeWaitChips.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { PhoneTask } from '../state/usePhoneBoard';

// Status, blocked and kind badges: the row and the detail head show the same set. `max` folds
// wait chips past it into `+n`.
defineProps<{ task: PhoneTask; max?: number }>();
</script>

<template>
  <Badge v-if="task.task.kind === 'parked'" data-testid="task-status">{{
    t('space.ade.board.notMerging.label')
  }}</Badge>
  <Badge v-else data-testid="task-status">{{ task.status.text }}</Badge>
  <span v-if="task.status.waitingOn" class="text-muted-foreground" data-testid="task-waiting-on">{{
    task.status.waitingOn
  }}</span>
  <Badge v-if="task.blocked" variant="error" data-testid="plan-blocked">{{
    t('space.common.status.blocked.status')
  }}</Badge>
  <Badge v-if="task.task.kind === 'review'" variant="info" data-testid="task-kind">{{
    t('space.ade.board.branchTag.review.label')
  }}</Badge>
  <Badge v-else-if="task.orchestrator" variant="info" data-testid="task-kind">{{
    t('space.ade.orchestrator.badge.label')
  }}</Badge>
  <AdeWaitChips :items="task.waits" :max="max" />
</template>
