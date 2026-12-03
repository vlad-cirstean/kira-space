// @kira/git-ui `mount` is a dynamic import: static imports pulled ~426 KB gzip into the launch
// chunk. Only the first graph or review mount pays.
export type GitUiModule = typeof import('@kira/git-ui');

let gitUiModule: Promise<GitUiModule> | undefined;

/**
 * Loads the git-ui chunk once. A REJECTED import is never cached, else one failed load poisons
 * every later mount.
 */
export function loadGitUi(): Promise<GitUiModule> {
  if (!gitUiModule) {
    gitUiModule = import('@kira/git-ui').catch((err: unknown) => {
      gitUiModule = undefined;
      throw err;
    });
  }
  return gitUiModule;
}
