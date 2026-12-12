<script setup lang="ts">
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { useDebounceFn } from '@vueuse/core';
import { useGuardedDraft } from '@workbench/behaviour/guardedDraft';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import SaveBar from '@workbench/components/SaveBar.vue';
import SaveConflictAlert from '@workbench/config/SaveConflictAlert.vue';
import CodeTextEditor from '@workbench/editor/CodeTextEditor.vue';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { computed, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue';
import {
  usePlaybookText,
  useSavePlaybook,
  useSaveStepYaml,
  useSaveWorkflowYaml,
  useStepYaml,
  useValidateStepYaml,
  useValidateWorkflowYaml,
  useWorkflowYaml,
} from '../queries';
import { useAdeWorkflowsUiStore } from '../state/adeWorkflowsUi';
import type { WorkflowError } from '../wire';

// Text editor of one config file. YAML kinds validate 300 ms after a keystroke; a playbook is
// free markdown with nothing to validate. An edited draft survives pushes, and a file changed
// elsewhere is refused (Reload, Overwrite).
const props = defineProps<{
  fileName: string;
  kind: 'step' | 'workflow' | 'playbook';
  entryError: WorkflowError | null;
  testidPrefix: string;
}>();

interface FileText {
  value: string;
  hash: string;
}

const wfUi = useAdeWorkflowsUiStore();
const file = () => props.fileName;
const asText = (value?: string, hash?: string): FileText | undefined =>
  value === undefined || hash === undefined ? undefined : { value, hash };

// One binding per kind: its read query, save mutation, optional validator and editor language.
function bind(kind: typeof props.kind) {
  if (kind === 'playbook') {
    const q = usePlaybookText(file);
    const save = useSavePlaybook();
    return {
      language: 'markdown',
      ariaKey: 'space.ade.workflows.playbooks.field.aria',
      read: () => asText(q.data.value?.text, q.data.value?.hash),
      refetch: async () => {
        const d = (await q.refetch()).data;
        return asText(d?.text, d?.hash);
      },
      write: (text: string, baseHash: string) =>
        save.mutateAsync({ fileName: props.fileName, text, baseHash }),
      validate: null,
    } as const;
  }
  const step = kind === 'step';
  const q = step ? useStepYaml(file) : useWorkflowYaml(file);
  const save = step ? useSaveStepYaml() : useSaveWorkflowYaml();
  const validate = step ? useValidateStepYaml() : useValidateWorkflowYaml();
  return {
    language: 'yaml',
    ariaKey: 'space.ade.workflows.yaml.field.aria',
    read: () => asText(q.data.value?.yaml, q.data.value?.hash),
    refetch: async () => {
      const d = (await q.refetch()).data;
      return asText(d?.yaml, d?.hash);
    },
    write: (text: string, baseHash: string) =>
      save.mutateAsync({ fileName: props.fileName, yaml: text, baseHash }),
    validate: (text: string) => validate.mutateAsync({ yaml: text }).then((r) => r.error),
  } as const;
}
const binding = bind(props.kind);

const checked = ref<{ error: WorkflowError | null } | null>(null);
const guard = useGuardedDraft<string>({
  initial: '',
  source: () => binding.read(),
  refetch: binding.refetch,
  write: binding.write,
});
const { draft, dirty } = guard;

const error = computed(() => (checked.value ? checked.value.error : props.entryError));
const message = computed(() => {
  const e = error.value;
  if (!e) return '';
  const text = e.message.replace(/^✕\s*/, '');
  return e.line > 0
    ? t('space.ade.workflows.yaml.lineError.error', { line: e.line, text })
    : t('space.ade.workflows.yaml.fileError.error', { text });
});

const problem = computed(() => {
  const e = error.value;
  return e && e.line > 0 ? { line: e.line, message: message.value } : null;
});

const runValidate = useDebounceFn(async () => {
  const text = draft.value;
  try {
    const err = await binding.validate?.(text);
    if (draft.value === text) checked.value = { error: err ?? null };
  } catch (err) {
    if (draft.value === text) {
      checked.value = { error: { line: 0, message: errorText(err) } };
    }
  }
}, TIMING.preview);

watch(dirty, (v) => {
  wfUi.dirty = v;
});

const saveNow = (): Promise<boolean> => guard.save();

function discard(): void {
  guard.discard();
  checked.value = null;
}

async function reload(): Promise<void> {
  await guard.reload();
  checked.value = null;
}

function onInput(v: string | number): void {
  guard.edit(String(v));
  if (binding.validate) void runValidate();
}

const root = useTemplateRef<HTMLElement>('root');
useShortcut(root, ['form.save'], () => void saveNow());

onBeforeUnmount(() => {
  wfUi.dirty = false;
});
</script>

<template>
  <div class="flex flex-col gap-1.5" ref="root" :data-testid="`${testidPrefix}-pane`">
    <SaveBar
      shortcut="form.save"
      :dirty="dirty"
      :saving="guard.saving.value"
      testid-prefix="ade-wf"
      @save="saveNow"
      @discard="discard"
    >
      <template #start>{{ t('space.ade.workflows.saveBar.applies.hint') }}</template>
    </SaveBar>
    <CodeTextEditor
      :model-value="draft"
      :language="binding.language"
      :ariaLabel="t(binding.ariaKey)"
      :problem="problem"
      class="h-72"
      :data-testid="testidPrefix"
      @update:model-value="onInput"
      @save="saveNow"
      @submit="saveNow"
    />
    <FieldError
      v-if="error"
      :id="`${testidPrefix}-msg-text`"
      class="font-data"
      :data-testid="`${testidPrefix}-msg`"
      >{{
        message
      }}</FieldError
    >
    <div
      v-else-if="binding.validate"
      class="text-kira-sm text-ok"
      :data-testid="`${testidPrefix}-msg`"
    >
      {{ t('space.ade.workflows.yaml.valid.status') }}
    </div>
    <SaveConflictAlert
      :error="guard.saveError.value ?? ''"
      :conflict="guard.conflict.value"
      testid-prefix="ade-wf"
      @reload="reload"
      @overwrite="guard.overwrite"
    />
  </div>
</template>
