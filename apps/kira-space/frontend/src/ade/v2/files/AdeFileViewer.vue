<script setup lang="ts">
import type { FileContent } from '@shared/domain/repo';
import { useQueryClient } from '@tanstack/vue-query';
import EmptyState from '@theme/components/EmptyState.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue';
import { useFileEditStore } from '../../../state/fileEdit';
import { dropRepoFileTab, registerEditor } from '../../../views/repo/editors';
import FileEditStrips from '../../../views/repo/FileEditStrips.vue';
import { editContentOf, taskFileIo } from '../../../views/repo/fileEditIo';
import { loadMonaco, taskFileUri } from '../../../views/repo/monaco';
import { applyMountReveal, consumeReveal } from '../../../views/repo/reveal';
import { useFileEdit } from '../../../views/repo/useFileEdit';
import { type InlineBlameAttachParams, useInlineBlame } from '../../../views/repo/useInlineBlame';
import { useReadonlyFileViewer } from '../../../views/repo/useReadonlyFileViewer';
import { useAdeFilesUiStore } from './state/filesUi';
import { taskFileListKey, taskFileTabId, useTaskFileRead } from './useTaskFiles';

// Keyed by path: one instance shows one file, writable once it reads as UTF-8 text unless the task
// runs in a host. A refetch feeds the edit session, never replaces the model under a draft.
const props = defineProps<{ branchId: string; path: string; hostTask: boolean }>();
const filesUi = useAdeFilesUiStore();
const queryClient = useQueryClient();

const tabId = taskFileTabId(props.branchId, props.path);
const viewer = useReadonlyFileViewer({
  tabId,
  path: props.path,
  markdownReading: filesUi.reading[props.branchId] ?? false,
  persistReading: (reading) => {
    filesUi.reading[props.branchId] = reading;
  },
  testidPrefix: 'ade-files',
});
// biome-ignore lint/correctness/noUnusedVariables: bound by the template ref="readingPane"
const { container, readingPane, isMarkdown, view, viewOptions, renderedHtml } = viewer;

const inlineBlame = useInlineBlame();
let blameParams: InlineBlameAttachParams | null = null;

const query = useTaskFileRead(
  () => props.branchId,
  () => props.path,
);

type ViewState = 'loading' | 'found' | 'binary' | 'tooLarge' | 'missing' | 'error';
// Once the editor shows, later reads feed the edit session, never replace the view.
const shown = ref(false);
const gone = ref(false);
const state = computed<ViewState>(() => {
  if (gone.value) return 'missing';
  if (shown.value) return 'found';
  if (query.isError.value) return 'error';
  const data = query.data.value;
  if (!data) return 'loading';
  return data.kind === 'unchanged' ? 'found' : data.kind;
});
const errorMessage = computed(() => (query.error.value ? errorText(query.error.value) : ''));
const notUtf8 = computed(() => {
  const data = query.data.value;
  return shown.value && data?.kind === 'found' && data.notUtf8 === true;
});

const root = useTemplateRef<HTMLElement>('root');
const edit = useFileEdit({
  tabId,
  root,
  io: () => taskFileIo(props.branchId, props.path),
  mode: 'always',
  onText: (text) => viewer.setText(text),
  dropBlame: () => inlineBlame.dispose(),
  restoreBlame: () => {
    if (blameParams) inlineBlame.attach(blameParams);
  },
  // A save changes git status badges in the tree.
  onSaved: () => void queryClient.invalidateQueries({ queryKey: taskFileListKey(props.branchId) }),
  onGone: () => {
    teardownEditor();
    gone.value = true;
  },
});

const mounted = ref(false);
let editor: import('monaco-editor').editor.IStandaloneCodeEditor | null = null;
let mounting = false;
let latest: FileContent | null = null;

function teardownEditor(): void {
  edit.detach();
  viewer.dispose();
  inlineBlame.dispose();
  editor = null;
}

// Re-reads `latest` past an await, where control-flow narrowing would still hold the first read.
const newest = () => latest;

async function mountEditor(first: FileContent): Promise<void> {
  mounting = true;
  try {
    viewer.setText(first.text);
    const mod = await loadMonaco();
    if (!container.value || !mounted.value) return;
    const uri = taskFileUri(mod, props.branchId, props.path);
    const created = viewer.createEditor(mod, uri, first.text);
    if (!created) return;
    editor = created;
    // No reveal: this window has no graph and no git repo id on hand.
    blameParams = {
      source: { kind: 'task', branchId: props.branchId, path: props.path },
      editor: created,
      mod,
    };
    inlineBlame.attach(blameParams);
    const restored = registerEditor(tabId, uri, created);
    applyMountReveal(created, consumeReveal(tabId), restored, null);
    edit.attach(created, mod, props.hostTask ? null : editContentOf(first));
    shown.value = true;
    const next = newest();
    if (next && next !== first) edit.diskRead(editContentOf(next));
  } finally {
    mounting = false;
  }
}

onMounted(() => {
  mounted.value = true;
});

watch(
  () => query.data.value,
  (data) => {
    if (!data || data.kind === 'unchanged') return;
    latest = data;
    if (editor) edit.diskRead(editContentOf(data));
    else if (data.kind === 'found' && !mounting) void mountEditor(data);
  },
  { immediate: true },
);

// Reading shows the live buffer, not the last read.
function onViewToggle(next: 'source' | 'reading'): void {
  if (next === 'reading' && editor) viewer.setText(editor.getValue());
  viewer.onViewChange(next);
}

onUnmounted(() => {
  mounted.value = false;
  teardownEditor();
  // Not a tab: no close hook ends the session or drops the model, so do both here.
  useFileEditStore().end(tabId);
  dropRepoFileTab(tabId);
});
</script>

<template>
  <div
    ref="root"
    class="flex h-full min-h-0 w-full flex-col"
    data-testid="ade-files-viewer"
    :data-path="path"
  >
    <template v-if="state === 'loading' || state === 'found'">
      <ViewToolbar v-if="isMarkdown">
        <SecondaryTabs
          variant="segmented"
          :model-value="view"
          :items="viewOptions"
          data-testid="ade-files-view-toggle"
          @update:model-value="(v) => onViewToggle(v as 'source' | 'reading')"
        />
      </ViewToolbar>
      <FileEditStrips
        banner
        :dirty="edit.dirty.value"
        :saving="edit.saving.value"
        :conflict="edit.conflict.value"
        :error="edit.errorMessage.value"
        testid-prefix="ade-files"
        @save="edit.save()"
        @reload="edit.reload()"
        @overwrite="edit.overwrite()"
      />
      <Alert v-if="notUtf8" variant="info" strip data-testid="ade-files-not-utf8">
        <AlertDescription>{{ t('space.repo.file.notUtf8.error') }}</AlertDescription>
      </Alert>
      <!-- v-show, never v-if: the editor survives the toggle with its scroll and selection. -->
      <div
        v-show="!isMarkdown || view === 'source'"
        ref="container"
        class="monaco-host flex-1 min-h-0"
        data-testid="ade-files-editor"
      />
      <!-- markdown-it's html: false escapes literal HTML, so this v-html is safe. -->
      <div
        v-if="isMarkdown && view === 'reading'"
        ref="readingPane"
        class="kira-prose flex-1 min-h-0 overflow-auto text-fg bg-bg font-ui text-kira-md leading-normal p-3 [&>*]:max-w-prose [&>pre]:max-w-none [&>table]:max-w-none"
        data-testid="ade-files-markdown"
        v-html="renderedHtml"
      />
    </template>
    <EmptyState
      v-else-if="state === 'binary'"
      fill
      icon="file-binary"
      :title="t('space.repo.view.binaryPreview.empty')"
    />
    <EmptyState
      v-else-if="state === 'tooLarge'"
      fill
      icon="warning"
      :title="t('space.repo.view.tooLargePreview.empty')"
    />
    <EmptyState
      v-else-if="state === 'missing'"
      fill
      icon="warning"
      :title="t('space.repo.view.missing.empty')"
    />
    <EmptyState
      v-else
      fill
      icon="warning"
      :title="t('space.repo.view.openFileFailed.error')"
      :description="errorMessage || undefined"
      data-testid="ade-files-viewer-error"
    />
  </div>
</template>
