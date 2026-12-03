import type { GoToFileOutcome } from '@kira/git-ipc';
import type { BridgeClient } from '../bridge/client.ts';
import { copyToClipboard } from './clipboardActions.ts';

/**
 * The detail pane's single bundle of things its components can do, passed as one prop rather than
 * threading `BridgeClient` + `DetailState.announce` through `CommitMeta.vue`/`FileTree.vue`/
 * `DiffView.vue`.
 */
export interface DetailActions {
  /** Copies `text` via `clipboard.write` and feeds the resulting announcement into the shared
   *  live region — fire-and-forget from the caller's own perspective (a button click handler),
   *  since every copy site's feedback is the same live-region text plus its own local ~1.5s
   *  inline confirmation, never a value the caller needs to await. */
  copy(text: string, message: string): void;
  /** Feeds the "Open in editor"/"Go to file" outcome text into the same shared live region
   *  `copy`'s own announcements use — kept as a separate method (rather than routing through
   *  `copy`) because these are not clipboard outcomes and should never be confused for one in a
   *  test asserting which `clipboard.write` calls happened. */
  announce(text: string): void;
  /** "Open in editor": hands the same two blobs to the host's native diff.
   *
   *  `pinned` is required: no default, so a call site forgetting it is a type error, never a silent
   *  pin. `fallbackSha` (only `StashDetailPane.vue` has one) carries `entry.untrackedSha` through
   *  to `editor.openDiff`'s retry (the untracked-stash-file case). */
  openInEditor(params: {
    sha: string;
    path: string;
    originalPath: string | undefined;
    parentIndex: number;
    pinned: boolean;
    fallbackSha?: string;
  }): Promise<void>;
  /** "Open all changes": one host round trip composes and opens every changed file. The outcome is
   *  returned (unlike `openInEditor`) so the caller can announce files that silently failed to open.
   *  `parentIndex` is optional: a collapsed row has none, and the host default (parent 0) answers
   *  as an unexpanded row would show. */
  openAllChanges(params: {
    sha: string;
    parentIndex?: number;
  }): Promise<{ opened: number; failed: number; mode: 'multiDiff' | 'tabs' }>;
  /** "Go to file": `rev`/`path`/`line` are already resolved; this only makes the request. No caller
   *  remains since `DiffView.vue` was deleted; kept, unreachable, to match contract method
   *  `editor.goToFile`. */
  goToFile(params: { rev: string; path: string; line: number }): Promise<GoToFileOutcome>;
  /** Opens a change request in the external browser, never in place — the renderer never
   *  supplies a URL (`changeRequest.openExternal`'s own doc comment); it names the PR by number and the host
   *  composes/opens the URL itself. */
  openChangeRequest(params: { number: number }): Promise<void>;
  /** Opens an arbitrary URL found in a commit message body (`linkify.ts`) in the
   *  external browser. Unlike `openChangeRequest`, this URL is genuinely renderer-supplied — it is
   *  the untrusted commit message text itself, not something the host composes — so each host
   *  validates the URL's own shape rather than trusting it outright. */
  openExternalLink(url: string): Promise<void>;
  /** Reveals and selects `sha` in the graph. Review-row-only today (`ReviewCommitRow.vue`), but
   *  implemented in every bundle because `DetailActions` is one interface. `revealed: false` is a
   *  real answer (no pinned graph tab, or repo unknown to this window); callers announce it. */
  revealInGraph(params: { sha: string }): Promise<{ revealed: boolean }>;
}

/**
 * `announce` is a plain sink, not a `DetailState` instance: the two live regions this bundle can
 * feed (`App.vue`'s `DetailState`, `ReviewSessionState`'s `announcement`) each expose one method.
 */
export function createDetailActions(
  bridge: BridgeClient,
  announce: (text: string) => void,
  repoId: () => string | undefined,
): DetailActions {
  return {
    copy(text, message) {
      void copyToClipboard(bridge, text, message).then((outcome) => {
        announce(outcome.message);
      });
    },
    announce(text) {
      announce(text);
    },
    async openInEditor({ sha, path, originalPath, parentIndex, pinned, fallbackSha }) {
      const repo = repoId();
      if (!repo) return;
      await bridge.request('editor.openDiff', {
        repoId: repo,
        sha,
        path,
        ...(originalPath !== undefined ? { originalPath } : {}),
        parentIndex,
        pinned,
        ...(fallbackSha !== undefined ? { fallbackSha } : {}),
      });
    },
    async openAllChanges({ sha, parentIndex }) {
      const repo = repoId();
      if (!repo) throw new Error('createDetailActions: openAllChanges called with no active repo');
      return bridge.request('editor.openAllChanges', { repoId: repo, sha, parentIndex });
    },
    async goToFile({ rev, path, line }) {
      const repo = repoId();
      if (!repo) throw new Error('createDetailActions: goToFile called with no active repo');
      return bridge.request('editor.goToFile', { repoId: repo, rev, path, line });
    },
    async openChangeRequest({ number }) {
      const repo = repoId();
      if (!repo)
        throw new Error('createDetailActions: openChangeRequest called with no active repo');
      await bridge.request('changeRequest.openExternal', { repoId: repo, number });
    },
    async openExternalLink(url) {
      await bridge.request('link.openExternal', { url });
    },
    async revealInGraph({ sha }) {
      const repo = repoId();
      if (!repo) return { revealed: false };
      return bridge.request('graph.revealCommit', { repoId: repo, sha });
    },
  };
}
