<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { useCopy } from '@workbench/behaviour/clipboard';
import ConfigFileProblem from '@workbench/config/ConfigFileProblem.vue';
import { computed } from 'vue';
import { useImportPlaybook, usePlaybookText, useWorkflowYaml } from '../queries';
import { useAdeWorkflowsUiStore } from '../state/adeWorkflowsUi';
import type { PlaybookEntry, WorkflowEntry } from '../wire';
import AdeFilePane from './AdeFilePane.vue';

// One file editor: a playbook as markdown, an old-engine workflow as YAML with a way to convert
// it to a playbook.
const props = defineProps<{ entry: PlaybookEntry | WorkflowEntry; playbooks: PlaybookEntry[] }>();
const wfUi = useAdeWorkflowsUiStore();
const isPlaybook = computed(() => 'playbook' in props.entry);
const playbookText = usePlaybookText(() => (isPlaybook.value ? props.entry.fileName : ''));
const yaml = useWorkflowYaml(() => (isPlaybook.value ? '' : props.entry.fileName));
const text = computed(() =>
  isPlaybook.value ? playbookText.data.value?.text : yaml.data.value?.yaml,
);
const { copy, copied } = useCopy();
const importPlaybook = useImportPlaybook();
const surface = useTaskAction();
const convertError = surface.error;

const target = computed(() => props.entry.fileName.replace(/\.yaml$/, '.md'));
const convertBlock = computed(() => {
  if (props.entry.error) return t('space.ade.workflows.playbooks.convertBroken.tooltip');
  if (props.playbooks.some((p) => p.fileName === target.value)) {
    return t('space.ade.workflows.playbooks.convertExists.tooltip', { name: target.value });
  }
  return '';
});

async function convert(): Promise<void> {
  if (!(await wfUi.leave())) return;
  await surface.run(async () => {
    const created = await importPlaybook.mutateAsync({ path: props.entry.path });
    wfUi.workflowFile = created.fileName;
  });
}
</script>

<template>
  <div class="flex max-w-4xl flex-col gap-3" data-testid="ade-wf-editor">
    <div class="flex flex-wrap items-center gap-3">
      <TextTooltip v-if="!isPlaybook" :text="convertBlock">
        <span class="ml-auto">
          <Button
            variant="toolbar"
            size="kira"
            :disabled="!!convertBlock"
            :pending="importPlaybook.isPending.value"
            data-testid="ade-wf-convert"
            @click="convert"
            ><CodiconIcon name="arrow-right" :size="13" />
            {{ t('space.ade.workflows.playbooks.convert.label') }}
          </Button>
        </span>
      </TextTooltip>
      <Button
        variant="toolbar"
        size="kira"
        :class="isPlaybook ? 'ml-auto' : ''"
        :disabled="text === undefined"
        data-testid="ade-wf-copy"
        @click="text !== undefined && copy(text)"
        ><CodiconIcon name="copy" :size="13" />
        {{ copied ? t('common.copy.copied.announce') : t('common.action.copy.label') }}
      </Button>
    </div>
    <Alert v-if="convertError" variant="error" data-testid="ade-wf-convert-error"
      ><AlertDescription>{{ convertError }}</AlertDescription></Alert
    >
    <ConfigFileProblem :error="entry.error" class="shrink-0" />
    <AdeFilePane
      :kind="isPlaybook ? 'playbook' : 'workflow'"
      :file-name="entry.fileName"
      :entry-error="entry.error"
      :testid-prefix="isPlaybook ? 'ade-wf-md' : 'ade-wf-yaml'"
    />
  </div>
</template>
