// The engine-generic Monaco bootstrap (`loadMonaco`/`MonacoModule`/the theme definition), so every
// editor surface shares one memoised load. `MonacoModule`/`KIRA_EDITOR_THEME` are re-exported here
// so consumers import them from here.
export type { MonacoModule } from './monacoTheme';
export { KIRA_EDITOR_THEME } from './monacoTheme';

import type { MonacoModule } from './monacoTheme';

// Memoised so only the first editor surface pays the import cost; a session that opens neither an
// editor nor a repo file never downloads this chunk.
let monacoModule: Promise<MonacoModule> | undefined;

// The "one worker" guard: label 'editorWorkerService' gets the real worker (it backs
// IEditorWorkerService, where the diff editor computes its diff); anything else throws at first use
// rather than silently shipping a second worker if a future import pulls a language service back in.
function wireWorker(mod: MonacoModule): void {
  self.MonacoEnvironment = {
    getWorker(_moduleId: string, label: string): Worker {
      if (label === 'editorWorkerService') return new mod.EditorWorker();
      throw new Error(`kira: unexpected Monaco worker label ${label}`);
    },
  };
}

// `fixedOverflowWidgets: true` alone does not reparent a hover/suggest widget to `document.body`
// (pinned 0.56.0's `view.js` appends under the editor's own root absent an
// `overflowWidgetsDomNode`): `position: fixed` escapes an ancestor's `overflow: hidden` visually,
// but the widget stays a DOM descendant of `MonacoHost`'s root, which api-ui-consistency's
// `el.closest('.request-pane') === null` checks forbid. One body-level container, shared by every
// `MonacoHost` (as VS Code wires it), is created lazily and memoised like `loadMonaco()`.
let overflowContainer: HTMLElement | undefined;

/** The one shared `overflowWidgetsDomNode` every `MonacoHost.vue` passes: every hover/suggest widget
 *  from every editor ends up here, under `document.body`. */
export function overflowWidgetsContainer(): HTMLElement {
  if (!overflowContainer) {
    overflowContainer = document.createElement('div');
    // Every `--vscode-*` custom property Monaco defines is scoped to `.monaco-editor,
    // .monaco-diff-editor, .monaco-component`, so a plain `document.body` child carries none and a
    // reparented widget lost its palette (transparent background, unstyled text). Upstream puts
    // `monaco-editor` on the node handed to `overflowWidgetsDomNode`
    // (`multiDiffEditorWidgetImpl.js`), so this does the same. The app-owned class stays first for
    // `MonacoHost.vue`'s `:global(.kira-editor-overflow-widgets …)` rules.
    overflowContainer.className = 'kira-editor-overflow-widgets monaco-editor';
    document.body.appendChild(overflowContainer);
  }
  return overflowContainer;
}

/** Loads monaco-editor's chunk exactly once, wires the worker and defines the theme on first
 *  load — every subsequent call reuses the same resolved module. */
export function loadMonaco(): Promise<MonacoModule> {
  if (!monacoModule) {
    monacoModule = import('./monacoEntry')
      .then(async (mod) => {
        wireWorker(mod);
        const { defineKiraTheme } = await import('./monacoTheme');
        defineKiraTheme(mod);
        return mod;
      })
      .catch((err) => {
        // A rejected memoised promise would otherwise stay rejected for the rest of the page's
        // life — every MonacoHost that mounts afterwards awaits the same broken promise forever,
        // stuck on its own pending state with no way to recover short of a full reload. Forgetting
        // it here means the *next* call retries the import fresh instead.
        monacoModule = undefined;
        throw err;
      });
  }
  return monacoModule;
}
