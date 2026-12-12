<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import DetailHeader from '@theme/components/DetailHeader.vue';
import InlineState from '@theme/components/InlineState.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Input } from '@theme/components/ui/input';
import { Label } from '@theme/components/ui/label';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { paneFrame } from '@theme/lib/frames';
import { rowMeta, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import PanelHeader from '@workbench/components/PanelHeader.vue';
import { configName } from '@workbench/config/configName';
import { computed, ref } from 'vue';
import { useImportPlaybook, useNewPlaybook, useWorkflows } from '../queries';
import { useAdeWorkflowsUiStore } from '../state/adeWorkflowsUi';
import type { PlaybookEntry, WorkflowEntry } from '../wire';
import AdeWorkflowEditor from './AdeWorkflowEditor.vue';

const wfUi = useAdeWorkflowsUiStore();
const workflows = useWorkflows();
const importPlaybook = useImportPlaybook();
const newPlaybook = useNewPlaybook();

function rowClass(selected: boolean): string {
  return cn(
    rowVariants({ layout: 'double', selected }),
    'box-border w-full flex-col items-stretch gap-0.5 whitespace-normal px-2 py-2 text-left',
  );
}

const playbooks = computed(() => workflows.data.value?.playbooks ?? []);
const entries = computed(() => workflows.data.value?.workflows ?? []);
const current = computed<PlaybookEntry | WorkflowEntry | null>(() => {
  const all = [...playbooks.value, ...entries.value];
  return all.find((e) => e.fileName === wfUi.workflowFile) ?? all[0] ?? null;
});

const importOpen = ref(false);
const importPath = ref('');
const surface = useTaskAction();
const listError = surface.error;

function stepList(e: WorkflowEntry): string {
  return e.workflow ? e.workflow.steps.map((s) => s.name).join(' › ') : '';
}

function phaseList(e: PlaybookEntry): string {
  return e.playbook ? e.playbook.phases.join(' › ') : '';
}

function entryName(e: PlaybookEntry | WorkflowEntry): string {
  const named = 'playbook' in e ? e.playbook : e.workflow;
  return named?.name ?? configName(e.fileName);
}

const selectedFile = computed(() => current.value?.fileName ?? null);

async function pick(fileName: string): Promise<void> {
  if (fileName !== selectedFile.value && !(await wfUi.leave())) return;
  wfUi.workflowFile = fileName;
}

async function runImport(): Promise<void> {
  const path = importPath.value.trim();
  if (!path || !(await wfUi.leave())) return;
  await surface.run(async () => {
    const entry = await importPlaybook.mutateAsync({ path });
    wfUi.workflowFile = entry.fileName;
    importPath.value = '';
    importOpen.value = false;
  });
}

async function createNew(): Promise<void> {
  if (!(await wfUi.leave())) return;
  await surface.run(async () => {
    const entry = await newPlaybook.mutateAsync({ name: t('space.ade.workflows.page.new.label') });
    wfUi.workflowFile = entry.fileName;
  });
}
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 gap-0.5" data-testid="ade-workflows-tab">
    <div :class="cn(paneFrame, 'flex w-75 shrink-0 flex-col')" data-testid="ade-wf-list">
      <PanelHeader>
        {{ t('space.common.workflows.label') }}
        <template #actions>
          <Button
            variant="toolbar"
            size="kira"
            class="px-1.5"
            data-testid="ade-wf-import"
            @click="importOpen = !importOpen"
            ><CodiconIcon name="cloud-download" :size="13" />
            {{ t('space.ade.workflows.page.import.label') }}
          </Button>
          <Button
            variant="toolbar"
            size="kira"
            class="px-1.5"
            data-testid="ade-wf-new"
            @click="createNew"
            ><CodiconIcon name="add" :size="13" />{{ t('space.ade.workflows.page.new.label') }}
          </Button>
        </template>
      </PanelHeader>
      <div class="flex min-h-0 flex-1 flex-col gap-1 overflow-auto p-2">
        <div v-if="importOpen" class="flex flex-col gap-1 pb-2" data-testid="ade-wf-import-row">
          <div class="flex gap-1.5">
            <Label for="ade-wf-import-path" class="sr-only">{{
              t('space.ade.workflows.page.importPath.aria')
            }}</Label>
            <Input
              id="ade-wf-import-path"
              v-model="importPath"
              :placeholder="t('space.ade.workflows.page.importPath.example')"
              class="min-w-0 flex-1 font-data"
              data-testid="ade-wf-import-path"
              @keydown.enter="runImport"
            />
            <Button
              variant="dialog"
              size="kira-lg"
              :pending="importPlaybook.isPending.value"
              data-testid="ade-wf-import-go"
              @click="runImport"
            >
              {{ t('common.import.label') }}
            </Button>
          </div>
        </div>
        <Alert v-if="listError" variant="error" data-testid="ade-wf-error"
          ><AlertDescription>{{ listError }}</AlertDescription></Alert
        >
        <InlineState
          v-if="workflows.isSuccess.value && entries.length === 0 && playbooks.length === 0"
          kind="empty"
          data-testid="ade-wf-empty"
        >
          {{ t('space.ade.workflows.page.empty.emptyHint') }}
        </InlineState>
        <div
          class="px-1 text-kira-sm font-medium text-muted-foreground"
          data-testid="ade-wf-playbooks"
        >
          {{ t('space.ade.workflows.playbooks.section.label') }}
        </div>
        <button
          v-for="e in playbooks"
          :key="e.fileName"
          type="button"
          :class="rowClass(selectedFile === e.fileName)"
          data-testid="ade-wf-row"
          :data-file="e.fileName"
          :data-selected="selectedFile === e.fileName || undefined"
          @click="pick(e.fileName)"
        >
          <span class="flex w-full items-center gap-1.5">
            <span class="min-w-0 flex-1 truncate font-medium" data-testid="ade-wf-row-name">{{
              entryName(e)
            }}</span>
            <TextTooltip v-if="e.error" :text="e.error.message">
              <span class="shrink-0 text-error" data-testid="ade-wf-row-error"
                ><CodiconIcon :name="ICON.error" :size="13" /></span
              >
            </TextTooltip>
          </span>
          <span
            class="max-w-full truncate text-kira-sm text-muted-foreground"
            data-testid="ade-wf-row-steps"
            >{{
              phaseList(e)
            }}</span
          >
        </button>
        <template v-if="entries.length > 0">
          <div
            class="px-1 pt-3 text-kira-sm font-medium text-muted-foreground"
            data-testid="ade-wf-old-engine"
          >
            {{ t('space.ade.workflows.playbooks.oldEngine.label') }}
          </div>
          <button
            v-for="e in entries"
            :key="e.fileName"
            type="button"
            :class="rowClass(selectedFile === e.fileName)"
            data-testid="ade-wf-row"
            :data-file="e.fileName"
            :data-selected="selectedFile === e.fileName || undefined"
            @click="pick(e.fileName)"
          >
            <span class="flex w-full items-center gap-1.5">
              <span class="min-w-0 flex-1 truncate font-medium" data-testid="ade-wf-row-name">{{
                entryName(e)
              }}</span>
              <TextTooltip v-if="e.error" :text="e.error.message">
                <span class="shrink-0 text-error" data-testid="ade-wf-row-error"
                  ><CodiconIcon :name="ICON.error" :size="13" /></span
                >
              </TextTooltip>
            </span>
            <span
              class="max-w-full truncate text-kira-sm text-muted-foreground"
              data-testid="ade-wf-row-steps"
              >{{
                stepList(e)
              }}</span
            >
            <span :class="rowMeta" data-testid="ade-wf-row-used">{{
              t('space.ade.workflows.page.usedBy.label', { count: e.usedBy })
            }}</span>
          </button>
        </template>
        <div class="px-1 pt-3 text-kira-sm leading-normal text-subtle">
          {{ t('space.ade.workflows.page.intro.body') }}
        </div>
      </div>
    </div>
    <div :class="cn(paneFrame, 'flex flex-1 flex-col')">
      <DetailHeader :title="current ? entryName(current) : t('space.common.workflow.label')" />
      <div class="min-h-0 flex-1 overflow-auto p-3">
        <AdeWorkflowEditor
          v-if="current"
          :key="current.fileName"
          :entry="current"
          :playbooks="playbooks"
        />
      </div>
    </div>
  </div>
</template>
