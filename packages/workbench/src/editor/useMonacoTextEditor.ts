import { attachModelEditKeys, replaceAsUndoableEdit } from '@workbench/editor/modelEditKeys';
import { KIRA_EDITOR_THEME, loadMonaco, type MonacoModule } from '@workbench/editor/monaco';
import { onMounted, onUnmounted, type Ref, ref, watch } from 'vue';

type Editor = import('monaco-editor').editor.IStandaloneCodeEditor;
type Model = import('monaco-editor').editor.ITextModel;
type Disposable = import('monaco-editor').IDisposable;

/**
 * Mounts a Monaco text editor into `root`, bound two-way to `text`: model edits write `text`, an
 * outside write to `text` replaces the content as one undoable edit. `paint` draws markers on
 * ready and on `repaint()`.
 */
export function useMonacoTextEditor(
  root: Ref<HTMLElement | null>,
  text: Ref<string>,
  opts: {
    language: () => string;
    readonly: () => boolean | undefined;
    /** Read at mount, so a lazy value (the overflow container) is not made early. */
    options?: () => import('monaco-editor').editor.IStandaloneEditorConstructionOptions;
    /** Returned disposables are released on unmount, before the editor. */
    onReady?: (m: MonacoModule, e: Editor, model: Model) => Disposable[] | undefined;
    paint: (m: MonacoModule, model: Model) => void;
  },
): { ready: Ref<boolean>; editor: () => Editor | null; repaint: () => void } {
  const ready = ref(false);
  let mod: MonacoModule | null = null;
  let editor: Editor | null = null;
  let model: Model | null = null;
  let applyingExternal = false;
  let disposables: Disposable[] = [];

  function syncDebugText(): void {
    if (!__KIRA_DEBUG_HOOKS__) return;
    root.value?.setAttribute('data-kira-editor-text', model?.getValue() ?? text.value);
  }

  function repaint(): void {
    if (mod && model) opts.paint(mod, model);
  }

  onMounted(async () => {
    const loaded = await loadMonaco();
    if (!root.value) return;
    mod = loaded;
    model = loaded.editor.createModel(text.value, opts.language());
    const created = loaded.editor.create(root.value, {
      model,
      theme: KIRA_EDITOR_THEME,
      automaticLayout: true,
      readOnly: opts.readonly(),
      domReadOnly: opts.readonly(),
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      wordWrap: 'on',
      folding: false,
      glyphMargin: false,
      renderLineHighlight: 'none',
      occurrencesHighlight: 'off',
      quickSuggestions: false,
      padding: { top: 8, bottom: 8 },
      ...opts.options?.(),
    });
    editor = created;
    const target = model;
    disposables = [
      attachModelEditKeys(created, target),
      ...(opts.onReady?.(loaded, created, target) ?? []),
    ];
    target.onDidChangeContent(() => {
      if (!applyingExternal && model) text.value = model.getValue();
      syncDebugText();
    });
    ready.value = true;
    repaint();
    syncDebugText();
  });

  onUnmounted(() => {
    for (const d of disposables) d.dispose();
    disposables = [];
    editor?.dispose();
    model?.dispose();
    editor = null;
    model = null;
  });

  watch(text, (next) => {
    if (!model || model.getValue() === next) return;
    applyingExternal = true;
    replaceAsUndoableEdit(model, next);
    applyingExternal = false;
    syncDebugText();
  });

  watch(opts.readonly, (readOnly) => editor?.updateOptions({ readOnly, domReadOnly: readOnly }));

  return { ready, editor: () => editor, repaint };
}
