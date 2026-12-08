<script setup lang="ts">
import type { RoutedPrompt } from '@shared/domain/prompts';
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { errorText } from '../bridge/codedError';
import ConfirmDialogView from '../components/ConfirmDialogView.vue';
import { usePromptsControl } from './promptsQueries';
import { runningWorkText } from './runningWork';

// The routed `stop-work` popup: Stop all work on every host (ref "all") or one host. Stop all
// closes the router entry in Go; Cancel and X dismiss it.
const props = defineProps<{ entry: RoutedPrompt; more: number }>();
const control = usePromptsControl();
const queries = useQueryClient();
const host = computed(() => (props.entry.ref === 'all' ? '' : props.entry.ref));

const { data } = useQuery({
  queryKey: computed(() => ['work', 'live', host.value]),
  queryFn: () => control.workLive(host.value),
  staleTime: 0,
});
const stop = useMutation({
  mutationFn: () => control.workStopAll(host.value),
  onSuccess: () =>
    Promise.all([
      queries.invalidateQueries({ queryKey: ['work'] }),
      queries.invalidateQueries({ queryKey: ['lifecycle', 'quitStatus'] }),
    ]),
});
const dismiss = useMutation({ mutationFn: () => control.workDismissStopAll(host.value) });

const total = computed(() => {
  const s = data.value;
  return s ? s.agents + s.runs + s.scripts + s.other : 0;
});
const title = computed(() => {
  const name = data.value?.hosts.find((h) => h.host === host.value)?.name;
  return host.value && name
    ? t('workbench.stopHostConfirm.title', { name })
    : t('workbench.stopWorkConfirm.title');
});
const message = computed(() => (data.value ? runningWorkText(data.value) : ''));
const error = computed(() => {
  const e = stop.error.value ?? dismiss.error.value;
  return e ? errorText(e) : '';
});
</script>

<template>
  <ConfirmDialogView
    open
    tone="danger"
    :title="title"
    :message="message"
    :confirm-label="t('common.action.stopAll.label')"
    :cancel-label="t('common.action.cancel.label')"
    :confirm-disabled="!data || total === 0"
    :pending="stop.isPending.value || dismiss.isPending.value"
    :error="error"
    @confirm="stop.mutate()"
    @cancel="dismiss.mutate()"
  />
</template>
