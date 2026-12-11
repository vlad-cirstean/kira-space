<script setup lang="ts">
import type { ProofDetail } from '@shared/domain/proof';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Badge } from '@theme/components/ui/badge';
import { formatDateTime } from '@theme/format';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { useTaskHue } from '../../ade/v2/readQueries';
import TaskWindowTitleBar from '../../ade/v2/window/TaskWindowTitleBar.vue';
import { useTaskWindowTitle } from '../../ade/v2/window/useTaskWindowTitle';
import { control } from '../bridge/control';
import { useDeleteProof } from './queries';

const props = defineProps<{ detail: ProofDetail | null; steps: number; loading: boolean }>();
const hue = useTaskHue(() => props.detail?.taskId);
const { title: taskName } = useTaskWindowTitle(() => props.detail?.taskId);
const remove = useDeleteProof();
const confirmDialog = useConfirmDialogStore();

async function askDelete(detail: ProofDetail): Promise<void> {
  await confirmDialog.confirm({
    title: t('studio.proof.delete.title'),
    message: t('studio.proof.delete.body', { name: detail.name }),
    confirmLabel: t('common.action.delete.label'),
    tone: 'danger',
    run: () => remove.mutateAsync(detail.id),
  });
}
</script>

<template>
  <TaskWindowTitleBar
    :hue="hue"
    :icon="ICON.proof"
    :kind="t('studio.proof.kind.label')"
    :title="detail?.name ?? ''"
    :loading="loading"
    testid="proof-header"
    title-testid="proof-title"
  >
    <template v-if="detail" #meta>
      <span
        v-if="taskName"
        class="min-w-0 truncate text-kira-sm text-muted-foreground"
        data-testid="proof-task"
        >{{
          taskName
        }}</span
      >
      <span class="shrink-0 text-kira-sm text-muted-foreground" data-testid="proof-steps">{{
        t('studio.proof.session.steps.label', { count: steps })
      }}</span>
      <span class="shrink-0 text-kira-sm text-muted-foreground">{{
        formatDateTime(detail.closedAt)
      }}</span>
      <Badge v-if="detail.pending" variant="warn" class="shrink-0" data-testid="proof-pending">{{
        t('studio.proof.pending.label')
      }}</Badge>
      <span
        class="min-w-0 truncate font-data text-kira-sm text-muted-foreground"
        :aria-label="t('studio.proof.folder.path.aria')"
        data-testid="proof-path"
        >{{
          `proofs/${detail.slug}`
        }}</span
      >
    </template>
    <template v-if="detail" #actions>
      <slot />
      <TooltipIconButton
        icon="folder-opened"
        :label="t('studio.proof.folder.open.label')"
        variant="title"
        size="title"
        :icon-size="16"
        data-testid="proof-folder-open"
        @click="fireAndForget(control.proofOpenFolder(detail.id), 'proof.openFolder')"
      />
      <TooltipIconButton
        icon="folder"
        :label="t('studio.proof.folder.reveal.label')"
        variant="title"
        size="title"
        :icon-size="16"
        data-testid="proof-folder-reveal"
        @click="fireAndForget(control.proofRevealFolder(detail.id), 'proof.revealFolder')"
      />
      <TooltipIconButton
        icon="trash"
        :label="t('studio.proof.delete.tooltip')"
        variant="title"
        size="title"
        :icon-size="16"
        data-testid="proof-delete"
        @click="askDelete(detail)"
      />
    </template>
  </TaskWindowTitleBar>
</template>
