<script setup lang="ts">
import type { RoutedPrompt } from '@shared/domain/prompts';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { joinSentences, t } from '@theme/i18n';
import { computed, inject } from 'vue';
import { errorText } from '../bridge/codedError';
import ConfirmDialogView from '../components/ConfirmDialogView.vue';
import { appUpdateStoreKey } from '../state/createAppUpdateStore';
import { usePromptsControl } from './promptsQueries';
import { runningWorkText } from './runningWork';

// The routed `quit` popup, shown because work is running or files hold unsaved edits: Stop all ends
// the work, Keep running leaves what can stay (agents, runner work), and a quit discards the edits.
// Every dismissal cancels, and Go closes the router entry.
defineProps<{ entry: RoutedPrompt; more: number }>();
const control = usePromptsControl();
const app = inject(appUpdateStoreKey);
if (!app) throw new Error('appUpdateStoreKey is not provided');

const { data } = useQuery({
  queryKey: ['lifecycle', 'quitStatus'],
  queryFn: () => control.quitStatus(),
  staleTime: 0,
});
const confirm = useMutation({ mutationFn: (work: 'stop' | 'keep') => control.quitConfirm(work) });
const cancel = useMutation({ mutationFn: () => control.quitCancel() });

const total = computed(() => {
  const s = data.value;
  return s ? s.agents + s.runs + s.scripts + s.other : 0;
});
const keepable = computed(() => data.value?.keepable ?? 0);
const unsaved = computed(() => data.value?.unsaved ?? 0);
// Only unsaved files and no work: the quit stops nothing, it discards drafts.
const discardOnly = computed(() => total.value === 0 && unsaved.value > 0);
const message = computed(() => {
  const s = data.value;
  if (!s) return '';
  return joinSentences(
    !discardOnly.value && runningWorkText(s),
    s.unsaved > 0 && t('workbench.quitConfirm.unsaved.body', { count: s.unsaved }),
    s.keepable > 0 && s.keepable < total.value && t('workbench.quitConfirm.ending.body'),
  );
});
const error = computed(() => {
  const e = confirm.error.value ?? cancel.error.value;
  return e ? errorText(e) : '';
});
</script>

<template>
  <ConfirmDialogView
    open
    tone="danger"
    :title="t('workbench.quitConfirm.title', { app: app.appName })"
    :message="message"
    :confirm-label="
      discardOnly ? t('workbench.quitConfirm.discardQuit.label') : t('common.action.stopAll.label')
    "
    :secondary-label="keepable > 0 ? t('workbench.quitConfirm.keep.label') : ''"
    :cancel-label="t('common.action.cancel.label')"
    :pending="confirm.isPending.value || cancel.isPending.value"
    :error="error"
    @confirm="confirm.mutate('stop')"
    @secondary="confirm.mutate('keep')"
    @cancel="cancel.mutate()"
  />
</template>
