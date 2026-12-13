<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { useCopy } from '@workbench/behaviour/clipboard';
import { useGuardedDraft } from '@workbench/behaviour/guardedDraft';
import SaveBar from '@workbench/components/SaveBar.vue';
import ConfigFileProblem from '@workbench/config/ConfigFileProblem.vue';
import SaveConflictAlert from '@workbench/config/SaveConflictAlert.vue';
import CodeTextEditor from '@workbench/editor/CodeTextEditor.vue';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { computed, onBeforeUnmount, useTemplateRef, watch } from 'vue';
import { usePlaybookText, useSavePlaybook } from '../queries';
import { useAdeWorkflowsUiStore } from '../state/adeWorkflowsUi';
import type { WorkflowError } from '../wire';

// Markdown editor of one playbook: free text with nothing to validate. An edited draft survives
// pushes, and a file changed elsewhere is refused (Reload, Overwrite).
const props = defineProps<{ fileName: string; entryError: WorkflowError | null }>();

const wfUi = useAdeWorkflowsUiStore();
const q = usePlaybookText(() => props.fileName);
const save = useSavePlaybook();
const { copy, copied } = useCopy();
const asText = (value?: string, hash?: string) =>
  value === undefined || hash === undefined ? undefined : { value, hash };

const guard = useGuardedDraft<string>({
  initial: '',
  source: () => asText(q.data.value?.text, q.data.value?.hash),
  refetch: async () => {
    const d = (await q.refetch()).data;
    return asText(d?.text, d?.hash);
  },
  write: (text, baseHash) => save.mutateAsync({ fileName: props.fileName, text, baseHash }),
});
const { draft, dirty } = guard;

const message = computed(() => {
  const e = props.entryError;
  if (!e) return '';
  const text = e.message.replace(/^✕\s*/, '');
  return e.line > 0
    ? t('space.ade.workflows.yaml.lineError.error', { line: e.line, text })
    : t('space.ade.workflows.yaml.fileError.error', { text });
});

const problem = computed(() => {
  const e = props.entryError;
  return e && e.line > 0 ? { line: e.line, message: message.value } : null;
});

watch(dirty, (v) => {
  wfUi.dirty = v;
});

const saveNow = (): Promise<boolean> => guard.save();

function onInput(v: string | number): void {
  guard.edit(String(v));
}

const root = useTemplateRef<HTMLElement>('root');
useShortcut(root, ['form.save'], () => void saveNow());

onBeforeUnmount(() => {
  wfUi.dirty = false;
});
</script>

<template>
  <div class="flex max-w-4xl flex-col gap-3" data-testid="ade-wf-editor">
    <div class="flex items-center">
      <Button
        variant="toolbar"
        size="kira"
        class="ml-auto"
        :disabled="q.data.value === undefined"
        data-testid="ade-wf-copy"
        @click="q.data.value && copy(q.data.value.text)"
        ><CodiconIcon name="copy" :size="13" />
        {{ copied ? t('common.copy.copied.announce') : t('common.action.copy.label') }}
      </Button>
    </div>
    <ConfigFileProblem :error="entryError" class="shrink-0" />
    <div class="flex flex-col gap-1.5" ref="root" data-testid="ade-wf-md-pane">
      <SaveBar
        shortcut="form.save"
        :dirty="dirty"
        :saving="guard.saving.value"
        testid-prefix="ade-wf"
        @save="saveNow"
        @discard="guard.discard"
      >
        <template #start>{{ t('space.ade.workflows.saveBar.applies.hint') }}</template>
      </SaveBar>
      <CodeTextEditor
        :model-value="draft"
        language="markdown"
        :ariaLabel="t('space.ade.workflows.playbooks.field.aria')"
        :problem="problem"
        class="h-72"
        data-testid="ade-wf-md"
        @update:model-value="onInput"
        @save="saveNow"
        @submit="saveNow"
      />
      <FieldError
        v-if="entryError"
        id="ade-wf-md-msg-text"
        class="font-data"
        data-testid="ade-wf-md-msg"
        >{{
          message
        }}</FieldError
      >
      <SaveConflictAlert
        :error="guard.saveError.value ?? ''"
        :conflict="guard.conflict.value"
        testid-prefix="ade-wf"
        @reload="guard.reload"
        @overwrite="guard.overwrite"
      />
    </div>
  </div>
</template>
