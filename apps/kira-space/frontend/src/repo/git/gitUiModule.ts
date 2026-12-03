// @kira/git-ui's `mount` is loaded by dynamic import: static imports from RepoGraphView.vue and RepoReviewView.vue (both reachable from workbench/tabViews.ts at boot) pulled git-ui (~426 KB gzip) plus git-core/git-ipc and seti-icons' inlined icon set into the eager launch chunk, even for a session that never opens a repo workspace.
// Mirrors views/repo/monaco.ts's memoized dynamic import: only the first repo graph/review mount pays.
export type GitUiModule = typeof import('@kira/git-ui');

let gitUiModule: Promise<GitUiModule> | undefined;

/** Loads `@kira/git-ui`'s chunk once; later calls reuse the resolved module. A REJECTED import is never cached (assigned back to `gitUiModule` only on resolve), the bug class fixed for `baseMemo` (reviewDecorations.ts): one failed chunk load would otherwise poison every later graph/review mount, since a rejected promise stays rejected. */
export function loadGitUi(): Promise<GitUiModule> {
  if (!gitUiModule) {
    gitUiModule = import('@kira/git-ui').catch((err: unknown) => {
      gitUiModule = undefined;
      throw err;
    });
  }
  return gitUiModule;
}
