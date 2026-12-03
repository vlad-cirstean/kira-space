// Memoized import like loadGitUi: the renderer chunk loads once per session; one transient failure
// does not break later terminals.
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
