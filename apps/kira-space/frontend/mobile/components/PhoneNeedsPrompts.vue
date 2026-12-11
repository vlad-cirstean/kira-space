<script setup lang="ts">
import { t } from '@theme/i18n';
import ConfirmDialogView from '@workbench/components/ConfirmDialogView.vue';
import type { useNeedsActions } from '../state/useNeedsActions';
import ReplySheet from './ReplySheet.vue';

defineProps<{ actions: ReturnType<typeof useNeedsActions> }>();
</script>

<template>
  <ReplySheet
    :open="actions.replying.value !== null"
    :session-id="actions.replying.value?.sessionId ?? ''"
    :context="actions.replying.value?.context ?? ''"
    @close="actions.replying.value = null"
  />
  <ConfirmDialogView
    touch
    tone="primary"
    :open="actions.takingOver.value !== null"
    :title="t('space.common.takeOverConfirm.title')"
    :message="
      t('mobile.needs.takeOverConfirm.body', { what: actions.takingOver.value?.what ?? '' })
    "
    :confirm-label="t('common.action.takeOver.label')"
    :pending="actions.takeOverPending.value"
    :error="actions.takeOverError.value"
    :testids="{
      root: 'confirm-dialog',
      close: 'confirm-close',
      confirm: 'confirm-yes',
      error: 'confirm-error',
    }"
    @cancel="actions.takingOver.value = null"
    @confirm="actions.confirmTakeOver"
  />
</template>
