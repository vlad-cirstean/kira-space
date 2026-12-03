// Memoized import like loadGitUi and loadMonaco: the renderer chunk loads once per session, and one
// transient failure does not break every later terminal.
let terminalRendererPromise: Promise<typeof import('./terminalRenderer')> | null = null;

export function loadTerminalRenderer(): Promise<typeof import('./terminalRenderer')> {
  if (!terminalRendererPromise) {
    terminalRendererPromise = import('./terminalRenderer').catch((err) => {
      terminalRendererPromise = null;
      throw err;
    });
  }
  return terminalRendererPromise;
}
