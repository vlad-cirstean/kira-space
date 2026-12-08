import { IS_MAC } from '@theme/shortcutText';

type Editor = import('monaco-editor').editor.ICodeEditor;
type Model = import('monaco-editor').editor.ITextModel;
type Disposable = import('monaco-editor').IDisposable;

// Playwright WebKit on Linux/Windows reports a Macintosh UA (IS_MAC true) but a real platform;
// keys follow the platform so Ctrl stays primary there.
const MAC_KEYS = IS_MAC && navigator.platform.startsWith('Mac');

/**
 * Select All, Undo and Redo through the model: their EditorOrNativeTextInputCommand focus check
 * fails in WebKit (Monaco 0.56.0) and falls to a native execCommand that does nothing.
 * macOS takes Cmd only: Ctrl+A / Ctrl+Z stay Monaco's emacs bindings there. Elsewhere Ctrl takes
 * them, and Ctrl+Y redoes (macOS has no Cmd+Y redo, Safari binds it to history).
 */
export function attachModelEditKeys(editor: Editor, model: Model): Disposable {
  return editor.onKeyDown((e) => {
    const primary = MAC_KEYS ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!primary || e.altKey) return;
    // Lowercased: Playwright's `Control+A` sends `key: 'A'`, capital and shiftless.
    const key = e.browserEvent.key.toLowerCase();
    if (key === 'a' && !e.shiftKey) {
      editor.setSelection(model.getFullModelRange());
    } else if (key === 'z') {
      void (e.shiftKey ? model.redo() : model.undo());
    } else if (key === 'y' && !MAC_KEYS && !e.shiftKey) {
      void model.redo();
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  });
}

/**
 * Replaces the whole text as one undo step: both pushStackElement calls are needed, one alone
 * leaves the write mergeable.
 */
export function replaceAsUndoableEdit(model: Model, text: string): void {
  model.pushStackElement();
  model.pushEditOperations(null, [{ range: model.getFullModelRange(), text }], () => null);
  model.pushStackElement();
}
