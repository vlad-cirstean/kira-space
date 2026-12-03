// Engine-generic Monaco bootstrap: every editor surface shares one memoised load.
export type { MonacoModule } from './monacoTheme';
export { KIRA_EDITOR_THEME } from './monacoTheme';

import type { MonacoModule } from './monacoTheme';

// Only the first editor surface pays the import cost; a session with no editor or repo file never
// downloads the chunk.
let monacoModule: Promise<MonacoModule> | undefined;

// 'editorWorkerService' gets the real worker (diff computation); any other label throws, so a
// future language-service import cannot silently ship a second.
function wireWorker(mod: MonacoModule): void {
  self.MonacoEnvironment = {
    getWorker(_moduleId: string, label: string): Worker {
      if (label === 'editorWorkerService') return new mod.EditorWorker();
      throw new Error(`kira: unexpected Monaco worker label ${label}`);
    },
  };
}

// 0.56.0 does not reparent hover/suggest widgets to `document.body` with `fixedOverflowWidgets`
// alone: they stay inside the editor root, which api-ui-consistency's `.request-pane` checks
// forbid. One lazy body-level container, shared by every `MonacoHost`.
let overflowContainer: HTMLElement | undefined;

export function overflowWidgetsContainer(): HTMLElement {
  if (!overflowContainer) {
    overflowContainer = document.createElement('div');
    // `--vscode-*` properties are scoped to `.monaco-editor`, so a reparented widget needs it, as
    // upstream does. The app class stays first for MonacoHost.vue's rules.
    overflowContainer.className = 'kira-editor-overflow-widgets monaco-editor';
    document.body.appendChild(overflowContainer);
  }
  return overflowContainer;
}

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
        // A rejected memoised promise stays rejected for the page's life; forgetting it lets the
        // next call retry the import.
        monacoModule = undefined;
        throw err;
      });
  }
  return monacoModule;
}
