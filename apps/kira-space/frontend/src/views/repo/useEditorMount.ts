import type { FileContent, FileRead } from '@shared/domain/repo';
import { errorText } from '@workbench/bridge/codedError';
import type { editor as MonacoEditor } from 'monaco-editor';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { editContentOf } from './fileEditIo';
import type { useFileEdit } from './useFileEdit';
import type { useReadonlyFileViewer } from './useReadonlyFileViewer';

type ViewState = 'loading' | 'found' | 'binary' | 'tooLarge' | 'missing' | 'error';

interface Options {
  data: () => FileRead | undefined;
  failed: () => boolean;
  error: () => unknown;
  edit: Pick<ReturnType<typeof useFileEdit>, 'diskRead'>;
  viewer: Pick<ReturnType<typeof useReadonlyFileViewer>, 'setText' | 'onViewChange'>;
  /** Builds and attaches the editor for the first found read; null when the view went away. */
  create: (first: FileContent) => Promise<MonacoEditor.IStandaloneCodeEditor | null>;
}

/**
 * Drives an always-editable file view from its read query: the first found read builds the editor,
 * every later read feeds the edit session and never replaces the view or the model under a draft.
 */
export function useEditorMount(o: Options) {
  const shown = ref(false);
  const gone = ref(false);
  const mounted = ref(false);
  let editor: MonacoEditor.IStandaloneCodeEditor | null = null;
  let mounting = false;
  let latest: FileContent | null = null;

  const state = computed<ViewState>(() => {
    if (gone.value) return 'missing';
    if (shown.value) return 'found';
    if (o.failed()) return 'error';
    const data = o.data();
    if (!data) return 'loading';
    return data.kind === 'unchanged' ? 'found' : data.kind;
  });
  const errorMessage = computed(() => (o.error() ? errorText(o.error()) : ''));
  const notUtf8 = computed(() => {
    const data = o.data();
    return shown.value && data?.kind === 'found' && data.notUtf8 === true;
  });

  const readOnly = computed(() => {
    const data = o.data();
    return shown.value && data?.kind === 'found' && data.readOnly === true;
  });

  // Re-reads `latest` past an await, where control-flow narrowing would still hold the first read.
  const newest = () => latest;

  async function mountEditor(first: FileContent): Promise<void> {
    mounting = true;
    try {
      const created = await o.create(first);
      if (!created) return;
      editor = created;
      shown.value = true;
      const next = newest();
      if (next && next !== first) o.edit.diskRead(editContentOf(next));
    } finally {
      mounting = false;
    }
  }

  onMounted(() => {
    mounted.value = true;
  });
  onUnmounted(() => {
    mounted.value = false;
  });

  watch(
    o.data,
    (data) => {
      if (!data || data.kind === 'unchanged') return;
      latest = data;
      if (editor) o.edit.diskRead(editContentOf(data));
      else if (data.kind === 'found' && !mounting) void mountEditor(data);
    },
    { immediate: true },
  );

  return {
    state,
    errorMessage,
    notUtf8,
    readOnly,
    gone,
    isLive: () => mounted.value,
    reset: () => {
      editor = null;
    },
    // Reading shows the live buffer, not the last read.
    onViewToggle: (next: 'source' | 'reading') => {
      if (next === 'reading' && editor) o.viewer.setText(editor.getValue());
      o.viewer.onViewChange(next);
    },
  };
}
