<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { computed } from 'vue';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';

// Reply and Terminal for a question, Terminal for a finished or idle session, Acknowledge for a
// sandbox denial, Attach for a worktree; the caller gates each on its permission. Other kinds show
// nothing.
const props = defineProps<{
  kind: string;
  sessionId: string;
  taskId: string;
  worktree?: { codeRepoId: string; path: string };
}>();
defineEmits<{ reply: [] }>();

const terminal = computed(
  () => props.kind === 'question' || props.kind === 'finished' || props.kind === 'idle long',
);
const shown = computed(
  () => terminal.value || props.kind === 'sandbox blocked' || props.kind === 'worktree unattached',
);

const writes = useAdeWrites();
const surface = useTaskAction();

function acknowledge(): void {
  void surface.run(() =>
    writes.ackSandboxDenial.mutateAsync({ taskId: props.taskId, key: newIntentKey() }),
  );
}

function attach(): void {
  const w = props.worktree;
  if (!w) return;
  void surface.run(() =>
    writes.attachWorktree.mutateAsync({
      taskId: props.taskId,
      codeRepoId: w.codeRepoId,
      path: w.path,
      key: newIntentKey(),
    }),
  );
}
</script>

<template>
  <span v-if="shown" class="flex flex-col gap-1">
    <span class="flex gap-2 pt-1">
      <Button
        v-if="kind === 'question'"
        size="touch"
        variant="dialog-primary"
        data-testid="needs-reply"
        @click="$emit('reply')"
      >
        {{ t('space.common.reply.label') }}
      </Button>
      <Button v-if="terminal" size="touch" as-child variant="dialog">
        <RouterLink :to="{ name: 'terminal', params: { sessionId } }" data-testid="needs-terminal">
          {{ t('common.module.terminal.label') }}
        </RouterLink>
      </Button>
      <Button
        v-if="kind === 'sandbox blocked'"
        size="touch"
        variant="dialog-primary"
        :pending="surface.pending.value"
        data-testid="needs-sandbox-ack"
        @click="acknowledge"
      >
        {{ t('space.ade.needs.action.acknowledge.label') }}
      </Button>
      <Button
        v-if="kind === 'worktree unattached'"
        size="touch"
        variant="dialog"
        :pending="surface.pending.value"
        data-testid="needs-worktree-attach"
        @click="attach"
      >
        {{ t('common.action.attach.label') }}
      </Button>
    </span>
    <Alert v-if="surface.error.value" variant="error" strip data-testid="needs-error">
      <AlertDescription>{{ surface.error.value }}</AlertDescription>
    </Alert>
  </span>
</template>
