<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { computed } from 'vue';
import { useAttachWorktree } from '../queries';
import { useBoard } from '../readQueries';

// Worktrees found in the task's repos that may be its own; the person picks.
const props = defineProps<{ taskId: string }>();

const board = useBoard();
const attach = useAttachWorktree();
const surface = useTaskAction();
const error = surface.error;
const list = computed(() =>
  (board.data.value?.unattached ?? []).filter((w) => w.candidates.includes(props.taskId)),
);

function run(w: { codeRepoId: string; path: string }): void {
  void surface.run(() =>
    attach.mutateAsync({ taskId: props.taskId, codeRepoId: w.codeRepoId, path: w.path }),
  );
}
</script>

<template>
  <div v-if="list.length" class="flex flex-col gap-1" data-testid="ade-unattached">
    <Alert v-for="w in list" :key="w.path" variant="info" strip data-testid="ade-unattached-row">
      <AlertDescription>
        <span class="flex items-center gap-2">
          <span class="min-w-0 flex-1 truncate">{{
            t('space.ade.needs.what.worktreeUnattached.label', { path: w.path, branch: w.branch })
          }}</span>
          <Button
            size="kira"
            variant="dialog-primary"
            :pending="attach.isPending.value"
            data-testid="ade-unattached-attach"
            @click="run(w)"
            >{{
              t('common.action.attach.label')
            }}</Button
          >
        </span>
      </AlertDescription>
    </Alert>
    <Alert v-if="error" variant="error" data-testid="ade-unattached-error"
      ><AlertDescription>{{ error }}</AlertDescription></Alert
    >
  </div>
</template>
