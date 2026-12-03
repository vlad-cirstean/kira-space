import type { GoToFileOutcome } from '@kira/git-ipc';
import type { BridgeClient } from '../bridge/client.ts';
import { copyToClipboard } from './clipboardActions.ts';

/** The detail pane's action bundle, passed as one prop instead of threading `BridgeClient` + `DetailState.announce`
 *  through components. */
export interface DetailActions {
  /** Copies via `clipboard.write` and feeds the announcement into the shared live region. Fire-and-forget: feedback
   *  is the live-region text plus a local ~1.5s confirmation. */
  copy(text: string, message: string): void;
  /** Feeds "Open in editor"/"Go to file" outcome text into the shared live region; separate from `copy` since these
   *  are not clipboard outcomes. */
  announce(text: string): void;
  /** "Open in editor": hands the two blobs to the host's native diff. `pinned` is required so a forgotten call site
   *  is a type error, not a silent pin. `fallbackSha` (only `StashDetailPane.vue`) carries `entry.untrackedSha` to
   *  `editor.openDiff`'s retry. */
  openInEditor(params: {
    sha: string;
    path: string;
    originalPath: string | undefined;
    parentIndex: number;
    pinned: boolean;
    fallbackSha?: string;
  }): Promise<void>;
  /** "Open all changes": one host round trip opens every changed file; the outcome is returned so the caller can
   *  announce silent failures. `parentIndex` is optional (a collapsed row has none; host default is parent 0). */
  openAllChanges(params: {
    sha: string;
    parentIndex?: number;
  }): Promise<{ opened: number; failed: number; mode: 'multiDiff' | 'tabs' }>;
  /** "Go to file": `rev`/`path`/`line` are already resolved. No caller since `DiffView.vue` was deleted; kept to
   *  match contract `editor.goToFile`. */
  goToFile(params: { rev: string; path: string; line: number }): Promise<GoToFileOutcome>;
  /** Opens a change request in the external browser. The renderer never supplies a URL: it names the PR by number and
   *  the host composes it. */
  openChangeRequest(params: { number: number }): Promise<void>;
  /** Opens a URL from a commit message body (`linkify.ts`) externally. Unlike `openChangeRequest` the URL is
   *  untrusted renderer text, so each host validates its shape. */
  openExternalLink(url: string): Promise<void>;
  /** Reveals and selects `sha` in the graph (review rows only today; every bundle implements it). `revealed: false`
   *  is a real answer (no pinned graph tab, or repo unknown to this window); callers announce it. */
  revealInGraph(params: { sha: string }): Promise<{ revealed: boolean }>;
}

/** `announce` is a plain sink, not a `DetailState`: the two live regions (`App.vue`'s `DetailState`,
 *  `ReviewSessionState`'s `announcement`) each expose one method. */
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
