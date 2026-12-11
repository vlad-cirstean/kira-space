<script setup lang="ts">
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Button } from '@theme/components/ui/button';
import { CommandGroup, CommandItem } from '@theme/components/ui/command';
import { Field, FieldDescription, FieldError, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import {
  Popover,
  PopoverAnchor,
  PopoverBar,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
} from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { refDebounced } from '@vueuse/core';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import BranchPicker from '@workbench/components/pickers/BranchPicker.vue';
import { computed, ref, watch } from 'vue';
import HostPicker from '../../hosts/HostPicker.vue';
import { useRepos } from '../../repo/state/reposQueries';
import AdeLinkTarget from './AdeLinkTarget.vue';
import { firstWork, offsetToIso } from './board/calendar';
import { candidateGroups, candidateOf, candidateOptions } from './branchOptions';
import { AdeNotesEditor, prefetchNotesEditor } from './notes/asyncEditor';
import { usePlanModel } from './plan/usePlanModel';
import {
  prefetchCandidates,
  useAddExistingBranch,
  useAddHostLink,
  useCandidates,
  useCreateTask,
  useReadLinkText,
  useResolveHostLink,
} from './queries';
import { useAdeAddUiStore } from './state/adeAddUi';
import { useAdeBoardUiStore } from './state/adeBoardUi';
import { useAdeOpsStore } from './state/adeOps';

// A new task lands Today, or the next work day; repos are added later.
const ui = useAdeBoardUiStore();
const addUi = useAdeAddUiStore();
const open = computed({
  get: () => addUi.addOpen,
  set: (v) => {
    addUi.addOpen = v;
  },
});
const attachTo = computed(() => addUi.attachTo);
const tab = ref('new');
const tabItems = computed(() => [
  ...(addUi.attachTo
    ? []
    : [{ value: 'new', label: t('space.ade.board.newTask.label'), testid: 'ade-add-tab-new' }]),
  { value: 'branch', label: t('space.ade.add.tabBranch.label'), testid: 'ade-add-tab-branch' },
]);
function warm(): void {
  prefetchNotesEditor();
  void prefetchCandidates();
}
const surface = useTaskAction();
const error = surface.error;

const repos = useRepos();
const repoLabel = (id: string): string => {
  const r = repos.data.value?.repos.find((x) => x.codeRepoId === id);
  return r?.nickname || r?.name || id;
};

const q = ref('');
const title = ref('');
const linkText = ref('');
const notes = ref('');
const kind = ref<'task' | 'orchestrator'>('task');
const hostId = ref('');
const kindItems = computed(() => [
  { value: 'task', label: t('common.task.label'), testid: 'ade-nw-kind-task' },
  {
    value: 'orchestrator',
    label: t('space.ade.orchestrator.badge.label'),
    testid: 'ade-nw-kind-orchestrator',
  },
]);
const createTask = useCreateTask();
const { model, today } = usePlanModel();

watch(open, (o) => {
  if (!o) {
    addUi.attachTo = null;
    return;
  }
  surface.reset();
  if (addUi.attachTo) tab.value = 'branch';
});

const cantAdd = computed(
  () => (title.value.trim() === '' && linkText.value.trim() === '') || createTask.isPending.value,
);

async function createFrom(taskTitle: string, link: string): Promise<void> {
  await surface.run(async () => {
    const task = await createTask.mutateAsync({
      title: taskTitle,
      jira: null,
      linkText: link,
      hostUrl: '',
      notes: notes.value,
      codeRepoIds: [],
      workflowId: '',
      bases: {},
      day: model.value ? offsetToIso(today.value, firstWork(model.value.cal, 0)) : today.value,
      kind: kind.value,
      hostId: kind.value === 'task' && hostId.value ? hostId.value : undefined,
    });
    ui.select(task.id);
    title.value = '';
    linkText.value = '';
    notes.value = '';
    kind.value = 'task';
    hostId.value = '';
    q.value = '';
    open.value = false;
  });
}

const addNew = () => createFrom(title.value.trim(), linkText.value.trim());
function submitNew(): void {
  if (!cantAdd.value) void addNew();
}

// What the link field holds, as the backend reads it (offline); settled once typing pauses.
const newText = refDebounced(
  computed(() => linkText.value.trim()),
  TIMING.search,
);
const newReading = useReadLinkText(newText);
const newReadingText = computed(() => {
  if (newText.value === '' || newText.value !== linkText.value.trim() || !newReading.data.value) {
    return '';
  }
  const r = newReading.data.value;
  return r.kind === '' || r.kind === 'branch' ? t('space.ade.add.link.notTracker.hint') : r.label;
});

const candidates = useCandidates(
  () => '',
  () => open.value && tab.value === 'branch',
);
const addBranch = useAddExistingBranch();
const ops = useAdeOpsStore();
const candidateList = computed(() => candidates.data.value?.branches ?? []);
const multiRepo = computed(() => new Set(candidateList.value.map((b) => b.codeRepoId)).size > 1);
const options = computed(() =>
  candidateOptions(candidateList.value, repoLabel, Date.now(), multiRepo.value),
);
const groups = computed(() =>
  multiRepo.value ? candidateGroups(candidateList.value, repoLabel) : [],
);
const listError = computed(() =>
  candidates.error.value ? errorText(candidates.error.value) : null,
);

// What the search holds, as the backend reads it: a PR or branch link opens its target, an issue
// or Jira link offers a new task, anything else searches the list.
const searched = refDebounced(
  computed(() => q.value.trim()),
  TIMING.search,
);
const reading = useReadLinkText(searched);
const settled = computed(() => searched.value === q.value.trim());
const readKind = computed(() => (settled.value ? (reading.data.value?.kind ?? '') : ''));
const isTarget = computed(() => readKind.value === 'changeRequest' || readKind.value === 'branch');
const isIntake = computed(() => readKind.value === 'issue' || readKind.value === 'jira');
// Attach mode cannot make a task: it asks the host, whose refusal names the way forward.
const showTarget = computed(() => isTarget.value || (isIntake.value && !!attachTo.value));
const showIntake = computed(() => isIntake.value && !attachTo.value);
const hidesList = computed(() => showTarget.value || showIntake.value);
const link = useResolveHostLink(searched, showTarget);
const addLink = useAddHostLink();
const linkPending = computed(
  () => link.isFetching.value || (q.value.trim() !== '' && !settled.value),
);

async function pickLink(): Promise<void> {
  await surface.run(async () => {
    const res = await addLink.mutateAsync({
      url: searched.value,
      taskId: attachTo.value?.taskId ?? '',
    });
    ui.select(res.task.id);
    open.value = false;
    q.value = '';
  });
}

async function pick(value: string): Promise<void> {
  surface.reset();
  const b = candidateOf(value);
  const taskId = attachTo.value?.taskId ?? '';
  open.value = false;
  // Background add: chip on the task when attaching, error toast on failure.
  await ops.run(
    {
      id: `attachBranch:${b.codeRepoId}:${b.name}`,
      kind: 'attachBranch',
      taskId: taskId || undefined,
    },
    async () => {
      const res = await addBranch.mutateAsync({ codeRepoId: b.codeRepoId, name: b.name, taskId });
      ui.select(res.task.id);
    },
  );
}
</script>

<template>
  <Popover v-model:open="open">
    <PopoverAnchor as-child>
      <TextTooltip
        :text="t('space.ade.add.trigger.label')"
        :shortcut="moduleShortcut('ade', 'app.new')"
      >
        <PopoverTrigger as-child>
          <Button variant="toolbar" size="kira" data-testid="ade-add" @pointerenter="warm">
            <CodiconIcon name="add" :size="13" />
            {{ t('space.ade.add.trigger.label') }}
          </Button>
        </PopoverTrigger>
      </TextTooltip>
    </PopoverAnchor>
    <PopoverContent align="end" flush class="w-120" data-testid="ade-add-popover">
      <PopoverBar>
        <SecondaryTabs v-model="tab" :items="tabItems" class="w-full" />
      </PopoverBar>
      <PopoverBody v-if="tab === 'new'" class="@container">
        <Field orientation="responsive">
          <FieldLabel for="ade-nw-title">{{ t('common.field.title.label') }}</FieldLabel>
          <Input
            id="ade-nw-title"
            v-model="title"
            :placeholder="t('space.ade.add.title.placeholder')"
            data-dialog-initial
            data-testid="ade-nw-title"
            @keydown.enter="submitNew"
          />
        </Field>
        <Field orientation="responsive">
          <FieldLabel for="ade-nw-link">{{ t('space.ade.add.link.label') }}</FieldLabel>
          <Input
            id="ade-nw-link"
            v-model="linkText"
            :placeholder="t('space.ade.add.link.placeholder')"
            data-testid="ade-nw-link"
            @keydown.enter="submitNew"
          />
          <FieldDescription v-if="newReadingText" data-testid="ade-nw-link-reading">{{
            newReadingText
          }}</FieldDescription>
        </Field>
        <Field orientation="responsive">
          <FieldLabel for="ade-nw-notes">{{ t('space.common.notes.label') }}</FieldLabel>
          <AdeNotesEditor
            id="ade-nw-notes"
            v-model="notes"
            compact
            :placeholder="t('space.ade.add.notes.placeholder')"
            data-testid="ade-nw-notes"
          />
        </Field>
        <Field orientation="responsive">
          <FieldLabel>{{ t('common.field.kind.label') }}</FieldLabel>
          <SecondaryTabs
            variant="choice"
            size="kira-lg"
            :aria-label="t('common.field.kind.label')"
            :items="kindItems"
            :model-value="kind"
            data-testid="ade-nw-kind"
            @update:model-value="(v) => (kind = v === 'orchestrator' ? 'orchestrator' : 'task')"
          />
          <FieldDescription v-if="kind === 'orchestrator'" data-testid="ade-nw-kind-hint">{{
            t('space.ade.orchestrator.kind.orchestrator.hint')
          }}</FieldDescription>
        </Field>
        <HostPicker
          v-model="hostId"
          :blocked="kind === 'orchestrator' ? t('space.hosts.picker.orchestrator.hint') : ''"
        />
        <Field orientation="responsive">
          <div class="flex items-center gap-3">
            <Button
              variant="dialog-primary"
              size="kira"
              :disabled="cantAdd"
              data-testid="ade-nw-add"
              @click="addNew"
            >
              {{ t('space.ade.add.addToToday.label') }}
            </Button>
            <span class="text-kira-sm text-subtle">{{
              t('space.ade.add.noBranchesYet.hint')
            }}</span>
          </div>
        </Field>
      </PopoverBody>
      <div v-else>
        <PopoverBody v-if="attachTo">
          <FieldDescription class="truncate" data-testid="ade-add-attach">
            <CatalogText k="space.ade.add.attach.label">
              <template #title
                ><span class="font-medium text-fg">{{ attachTo.title }}</span></template
              >
            </CatalogText>
          </FieldDescription>
        </PopoverBody>
        <BranchPicker
          v-model:search="q"
          inline
          testid="ade-branch"
          recent-key="ade.branch"
          :branches="hidesList ? [] : options"
          :groups="groups"
          :placeholder="t('space.ade.add.searchBranches.placeholder')"
          :search-placeholder="t('space.ade.add.searchBranches.placeholder')"
          :empty-text="hidesList ? '' : undefined"
          :loading="candidates.isPending.value"
          :refreshing="candidates.isFetching.value && !candidates.isPending.value"
          :error="listError"
          @select="(o) => pick(o.value)"
        >
          <template #top>
            <AdeLinkTarget
              v-if="showTarget"
              :target="link.data.value"
              :repo="repoLabel(link.data.value?.codeRepoId ?? '')"
              :pending="linkPending"
              :error="link.error.value ? errorText(link.error.value) : ''"
              :busy="addLink.isPending.value"
              :attach="!!attachTo"
              @add="pickLink"
            />
            <CommandGroup v-if="showIntake">
              <CommandItem
                value="__intake"
                data-testid="ade-branch-intake"
                @select="createFrom('', q.trim())"
              >
                <span class="min-w-0 truncate">{{
                  t('space.ade.add.branchIntake.label', { label: reading.data.value?.label ?? '' })
                }}</span>
              </CommandItem>
            </CommandGroup>
          </template>
        </BranchPicker>
      </div>
      <PopoverBody v-if="error">
        <FieldError data-testid="ade-add-error">{{ error }}</FieldError>
      </PopoverBody>
    </PopoverContent>
  </Popover>
</template>
