<script setup lang="ts">
import type { FileStat } from '@shared/domain/repo';
import EmptyState from '@theme/components/EmptyState.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { t } from '@theme/i18n';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from 'vue';
import { gitRepoIdFor } from '../../repo/git/hostHandlers';
import { useFileEditStore } from '../../state/fileEdit';
import type { RepoFileTabRecord } from '../../state/tabDomain';
import { useTabsStore } from '../../state/tabs';
import { noRepositoryMessage, repoIdOfTab } from '../../state/workspace';
import { knownRead, registerEditor, rememberRead, unmountEditor } from './editors';
import FileEditStrips from './FileEditStrips.vue';
import { FULL_COMMIT_ID, loadFileContent } from './fileContent';
import { repoFileIo } from './fileEditIo';
import { loadMonaco, peekModel, repoFileUri, repoRevisionFileUri } from './monaco';
import RepoFileEditBar from './RepoFileEditBar.vue';
import { applyMountReveal, consumeReveal } from './reveal';
import { useFileEdit } from './useFileEdit';
import { type InlineBlameAttachParams, useInlineBlame } from './useInlineBlame';
import { useReadonlyFileViewer } from './useReadonlyFileViewer';

const props = defineProps<{ tab: RepoFileTabRecord }>();
const tabsStore = useTabsStore();
const fileEdit = useFileEditStore();

type ViewState = 'loading' | 'found' | 'binary' | 'tooLarge' | 'missing' | 'error';
const state = ref<ViewState>('loading');
const errorMessage = ref('');

// Only true `markdown` (never `.mdx`) grows a toolbar. Opens on Source, restoring the choice per
// tab.
const viewer = useReadonlyFileViewer({
  tabId: props.tab.id,
  path: props.tab.path,
  markdownReading: props.tab.state.markdownReading,
  persistReading: (reading) =>
    tabsStore.patchRepoFileTabState(props.tab.id, { markdownReading: reading }),
  testidPrefix: 'repo-file',
});
// biome-ignore lint/correctness/noUnusedVariables: bound by the template ref="readingPane"
const { container, readingPane, isMarkdown, view, viewOptions, renderedHtml, onViewChange } =
  viewer;

const root = useTemplateRef<HTMLElement>('root');
// Only a worktree tab (not revision-pinned) whose file read as text can be edited.
const canEdit = computed(() => props.tab.state.rev === null && state.value === 'found');
let blameParams: InlineBlameAttachParams | null = null;

function teardownEditor(): void {
  disposeCursorSub?.();
  disposeCursorSub = null;
  edit.detach();
  viewer.dispose();
  inlineBlame.dispose();
  unmountEditor(props.tab.id);
}

const edit = useFileEdit({
  tabId: props.tab.id,
  root,
  io: () => {
    const repoId = repoIdOfTab(props.tab);
    return repoId ? repoFileIo(repoId, props.tab.path) : null;
  },
  mode: 'toggle',
  showSource: () => {
    if (viewer.isMarkdown.value && viewer.view.value === 'reading') viewer.onViewChange('source');
  },
  onText: (text) => viewer.setText(text),
  dropBlame: () => inlineBlame.dispose(),
  restoreBlame: () => {
    if (blameParams) inlineBlame.attach(blameParams);
  },
  onGone: () => {
    teardownEditor();
    state.value = 'missing';
  },
});

let disposeCursorSub: (() => void) | null = null;
const inlineBlame = useInlineBlame();

type ResolvedText = { text: string; stat?: FileStat } | { state: ViewState; message?: string };

// The tab's text: the model's draft mid-edit, the model for a fixed commit, else a read the backend
// skips while the file matches.
async function resolveText(
  repoId: string,
  rev: string | null,
  cachedModel: ReturnType<typeof peekModel>,
): Promise<ResolvedText> {
  // Back from a tab switch mid-edit: the cached model holds the draft, so skip the read that would
  // overwrite it.
  const draft = fileEdit.isEditing(props.tab.id) ? cachedModel : undefined;
  if (draft) return { text: draft.getValue() };
  fileEdit.end(props.tab.id);
  // A commit's content never changes: the last model is current.
  if (cachedModel && rev !== null && FULL_COMMIT_ID.test(rev))
    return { text: cachedModel.getValue() };
  const known = cachedModel ? knownRead(props.tab.id, [cachedModel.getVersionId()]) : null;
  const result = await loadFileContent(
    repoId,
    props.tab.path,
    rev,
    cachedModel && known?.stat
      ? { stat: known.stat, text: () => cachedModel.getValue() }
      : undefined,
  );
  if (result.kind === 'error') return { state: 'error', message: result.message };
  if (result.kind !== 'found') return { state: result.kind };
  return { text: result.text, stat: result.stat };
}

async function mount(): Promise<void> {
  const repoId = repoIdOfTab(props.tab);
  if (!repoId) {
    state.value = 'error';
    errorMessage.value = noRepositoryMessage();
    return;
  }

  const rev = props.tab.state.rev;
  const mod = await loadMonaco();
  const uri =
    rev === null
      ? repoFileUri(mod, repoId, props.tab.path)
      : repoRevisionFileUri(mod, repoId, props.tab.path, rev);
  const cachedModel = peekModel(uri);
  const loaded = await resolveText(repoId, rev, cachedModel);
  if ('state' in loaded) {
    state.value = loaded.state;
    errorMessage.value = loaded.message ?? '';
    return;
  }
  const { text, stat } = loaded;
  // Held on a ref so the reading view can render it too.
  viewer.setText(text);

  if (!container.value) return;

  const editor = viewer.createEditor(mod, uri, text);
  if (!editor) return;
  const restored = registerEditor(props.tab.id, uri, editor);
  const model = peekModel(uri);
  if (model && stat) rememberRead(props.tab.id, { stat, versionIds: [model.getVersionId()] });
  edit.attach(editor, mod);
  // Specs read the whole text here, as on the other editors.
  if (__KIRA_DEBUG_HOOKS__) {
    const sync = (): void =>
      container.value?.setAttribute('data-kira-editor-text', editor.getValue());
    sync();
    editor.onDidChangeModelContent(sync);
  }

  // Attached after the editor exists, when the setting is on and this window has a git record for
  // the repository; else a silent no-op.
  const gitRepoId = gitRepoIdFor(repoId);
  // A revision-pinned tab blames that revision's blob, so line numbers correspond.
  if (gitRepoId) {
    blameParams = {
      source: { kind: 'git', gitRepoId, path: props.tab.path, rev: rev ?? undefined },
      reveal: { gitRepoId, workspaceRepoId: repoId },
      editor,
      mod,
    };
    if (!fileEdit.isEditing(props.tab.id)) inlineBlame.attach(blameParams);
  }

  // A pending reveal (search or go-to-definition while unmounted) wins over the persisted
  // revealLine.
  applyMountReveal(editor, consumeReveal(props.tab.id), restored, props.tab.state.revealLine);

  // Debounced patch re-persists revealLine on scroll, so a restored session reopens near it.
  const sub = editor.onDidChangeCursorPosition((e) => {
    tabsStore.patchRepoFileTabState(props.tab.id, { revealLine: e.position.lineNumber });
  });
  disposeCursorSub = () => sub.dispose();

  state.value = 'found';
}

onMounted(() => void mount());

// A tab switch: the widget disposes, the model survives until a real close calls dropResources.
onUnmounted(teardownEditor);
</script>

<template>
  <div
    v-if="state === 'loading' || state === 'found'"
    ref="root"
    class="flex flex-col h-full w-full"
  >
    <ViewToolbar v-if="isMarkdown || canEdit">
      <SecondaryTabs
        v-if="isMarkdown && !edit.editing.value"
        variant="segmented"
        :model-value="view"
        :items="viewOptions"
        data-testid="repo-file-view-toggle"
        @update:model-value="(v) => onViewChange(v as 'source' | 'reading')"
      />
      <RepoFileEditBar
        v-if="canEdit"
        :editing="edit.editing.value"
        :dirty="edit.dirty.value"
        :saving="edit.saving.value"
        :locked="edit.busy.value"
        @edit="edit.enter()"
        @save="edit.save()"
        @done="edit.done()"
      />
    </ViewToolbar>
    <FileEditStrips
      :dirty="edit.dirty.value"
      :saving="edit.saving.value"
      :conflict="edit.conflict.value"
      :error="edit.errorMessage.value"
      :banner="false"
      testid-prefix="repo-file"
      @reload="edit.reload()"
      @overwrite="edit.overwrite()"
    />
    <!-- `v-show`, never `v-if`: the markdown toggle must hide the editor widget, not dispose -->
    <!-- it, so scroll, selection and find state survive. -->
    <div
      v-show="!isMarkdown || view === 'source'"
      ref="container"
      class="monaco-host flex-1 min-h-0"
      data-testid="repo-file-editor"
    />
    <!-- `markdown-it`'s `html: false` escapes literal HTML tags in the source, so this is the -->
    <!-- one safe `v-html` here. -->
    <div
      v-if="isMarkdown && view === 'reading'"
      ref="readingPane"
      class="kira-prose flex-1 min-h-0 overflow-auto text-fg bg-bg font-ui text-kira-md leading-normal p-3 [&>*]:max-w-prose [&>pre]:max-w-none [&>table]:max-w-none"
      data-testid="repo-file-markdown"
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
