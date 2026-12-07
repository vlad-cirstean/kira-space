import { KIRA_EDITOR_THEME, loadMonaco, type MonacoModule } from '@workbench/editor/monaco';
import { onMounted, onUnmounted, type Ref, ref, watch } from 'vue';

type Editor = import('monaco-editor').editor.IStandaloneCodeEditor;
type Model = import('monaco-editor').editor.ITextModel;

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
    onReady?: (m: MonacoModule, e: Editor, model: Model) => void;
    paint: (m: MonacoModule, model: Model) => void;
  },
): { ready: Ref<boolean>; editor: () => Editor | null; repaint: () => void } {
  const ready = ref(false);
  let mod: MonacoModule | null = null;
  let editor: Editor | null = null;
  let model: Model | null = null;
  let applyingExternal = false;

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
    const { KeyMod, KeyCode } = loaded;
    const target = model;
    // Select All, Undo and Redo fall through to a native textarea command in WebKit and do
    // nothing; run them on the model directly.
    created.onKeyDown((e) => {
      if (e.equals(KeyMod.CtrlCmd | KeyCode.KeyA)) {
        created.setSelection(target.getFullModelRange());
      } else if (e.equals(KeyMod.CtrlCmd | KeyCode.KeyZ)) {
        void target.undo();
      } else if (
        e.equals(KeyMod.CtrlCmd | KeyMod.Shift | KeyCode.KeyZ) ||
        e.equals(KeyMod.CtrlCmd | KeyCode.KeyY)
      ) {
        void target.redo();
      } else {
        return;
      }
      e.preventDefault();
      e.stopPropagation();
    });
    opts.onReady?.(loaded, created, target);
    target.onDidChangeContent(() => {
      if (!applyingExternal && model) text.value = model.getValue();
      syncDebugText();
    });
    ready.value = true;
    repaint();
    syncDebugText();
  });

  onUnmounted(() => {
    editor?.dispose();
    model?.dispose();
    editor = null;
    model = null;
  });

  watch(text, (next) => {
    if (!model || model.getValue() === next) return;
    applyingExternal = true;
    model.pushStackElement();
    model.pushEditOperations(null, [{ range: model.getFullModelRange(), text: next }], () => null);
    model.pushStackElement();
    applyingExternal = false;
    syncDebugText();
  });

  watch(opts.readonly, (readOnly) => editor?.updateOptions({ readOnly, domReadOnly: readOnly }));

  return { ready, editor: () => editor, repaint };
}
