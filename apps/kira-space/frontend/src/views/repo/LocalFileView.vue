<script setup lang="ts">
import type { FileContent } from '@shared/domain/repo';
import { useQuery } from '@tanstack/vue-query';
import EmptyState from '@theme/components/EmptyState.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue';
import { control } from '../../bridge/control';
import type { LocalFileTabRecord } from '../../state/tabDomain';
import { useTabsStore } from '../../state/tabs';
import { registerEditor, unmountEditor } from './editors';
import FileEditStrips from './FileEditStrips.vue';
import { editContentOf, localFileIo } from './fileEditIo';
import { loadMonaco, localFileUri, peekModel } from './monaco';
import { applyMountReveal, consumeReveal } from './reveal';
import { useFileEdit } from './useFileEdit';
import { useReadonlyFileViewer } from './useReadonlyFileViewer';

// File opened from outside the app in no imported repo: Monaco over `OpenedFilesService.Read` and
// `Write`, writable from the first read, no blame. A pending reveal places the cursor on mount.
const props = defineProps<{ tab: LocalFileTabRecord }>();
const tabsStore = useTabsStore();

const viewer = useReadonlyFileViewer({
  tabId: props.tab.id,
  path: props.tab.path,
  markdownReading: props.tab.state.markdownReading,
  persistReading: (reading) =>
    tabsStore.patchLocalFileTabState(props.tab.id, { markdownReading: reading }),
  testidPrefix: 'local-file',
});
// biome-ignore lint/correctness/noUnusedVariables: bound by the template ref="readingPane"
const { container, readingPane, isMarkdown, view, viewOptions, renderedHtml } = viewer;

// A remount re-reads: the file may have changed on disk. A focus refetch lands in the edit session
// as a disk read.
const query = useQuery({
  queryKey: ['openedFile', props.tab.path],
  queryFn: () => control.openedFilesRead(props.tab.path),
  gcTime: 0,
  refetchOnWindowFocus: true,
});

type ViewState = 'loading' | 'found' | 'binary' | 'tooLarge' | 'missing' | 'error';
// Once the editor shows, later reads feed the edit session, never replace the view.
const shown = ref(false);
const gone = ref(false);
const state = computed<ViewState>(() => {
  if (gone.value) return 'missing';
  if (shown.value) return 'found';
  if (query.isError.value) return 'error';
  const data = query.data.value;
  return data ? data.kind : 'loading';
});
const errorMessage = computed(() => (query.error.value ? errorText(query.error.value) : ''));
const notUtf8 = computed(() => shown.value && query.data.value?.notUtf8 === true);

const root = useTemplateRef<HTMLElement>('root');
const edit = useFileEdit({
  tabId: props.tab.id,
  root,
  io: () => localFileIo(props.tab.path),
  mode: 'always',
  onText: (text) => viewer.setText(text),
  onGone: () => {
    teardownEditor();
    gone.value = true;
  },
});

const mounted = ref(false);
let editor: import('monaco-editor').editor.IStandaloneCodeEditor | null = null;
let mounting = false;
let latest: FileContent | null = null;
let disposeCursorSub: (() => void) | null = null;

function teardownEditor(): void {
  disposeCursorSub?.();
  disposeCursorSub = null;
  edit.detach();
  viewer.dispose();
  unmountEditor(props.tab.id);
  editor = null;
}

// Re-reads `latest` past an await, where control-flow narrowing would still hold the first read.
const newest = () => latest;

async function mountEditor(first: FileContent): Promise<void> {
  mounting = true;
  try {
    viewer.setText(first.text);
    const mod = await loadMonaco();
    // Unmounted while the import was in flight.
    if (!container.value || !mounted.value) return;
    const uri = localFileUri(mod, props.tab.path);
    // A draft survives a tab switch in the cached model: keep it, the session reconciles with disk.
    const draft = edit.editing.value ? peekModel(uri) : undefined;
    const created = viewer.createEditor(mod, uri, draft ? draft.getValue() : first.text);
    if (!created) return;
    editor = created;
    const restored = registerEditor(props.tab.id, uri, created);
    applyMountReveal(created, consumeReveal(props.tab.id), restored, props.tab.state.revealLine);
    const sub = created.onDidChangeCursorPosition((e) => {
      tabsStore.patchLocalFileTabState(props.tab.id, { revealLine: e.position.lineNumber });
    });
    disposeCursorSub = () => sub.dispose();
    edit.attach(created, mod, editContentOf(first));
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
    if (!data) return;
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

// The session and draft survive a tab switch with the cached model, as repo-file.
onUnmounted(() => {
  mounted.value = false;
  teardownEditor();
});
</script>

<template>
  <div
    v-if="state === 'loading' || state === 'found'"
    ref="root"
    class="flex flex-col h-full w-full"
  >
    <ViewToolbar v-if="isMarkdown">
      <SecondaryTabs
        variant="segmented"
        :model-value="view"
        :items="viewOptions"
        data-testid="local-file-view-toggle"
        @update:model-value="(v) => onViewToggle(v as 'source' | 'reading')"
      />
    </ViewToolbar>
    <FileEditStrips
      banner
      :dirty="edit.dirty.value"
      :saving="edit.saving.value"
      :conflict="edit.conflict.value"
      :error="edit.errorMessage.value"
      testid-prefix="local-file"
      @save="edit.save()"
      @reload="edit.reload()"
      @overwrite="edit.overwrite()"
    />
    <Alert v-if="notUtf8" variant="info" strip data-testid="local-file-not-utf8">
      <AlertDescription>{{ t('space.repo.file.notUtf8.error') }}</AlertDescription>
    </Alert>
    <!-- v-show, never v-if: the editor widget keeps scroll, selection and find state across -->
    <!-- the toggle. -->
    <div
      v-show="!isMarkdown || view === 'source'"
      ref="container"
      class="monaco-host flex-1 min-h-0"
      data-testid="local-file-editor"
    />
    <!-- markdown-it's `html: false` escapes source HTML, so this v-html is safe. -->
    <div
      v-if="isMarkdown && view === 'reading'"
      ref="readingPane"
      class="kira-prose flex-1 min-h-0 overflow-auto text-fg bg-bg font-ui text-kira-md leading-normal p-3 [&>*]:max-w-prose [&>pre]:max-w-none [&>table]:max-w-none"
      data-testid="local-file-markdown"
      v-html="renderedHtml"
    />
  </div>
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
  />
</template>
