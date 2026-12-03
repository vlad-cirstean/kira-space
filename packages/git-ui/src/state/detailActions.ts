import type { GoToFileOutcome } from '@kira/git-ipc';
import type { BridgeClient } from '../bridge/client.ts';
import { copyToClipboard } from './clipboardActions.ts';

/** Passed as one prop instead of threading `BridgeClient` + `DetailState.announce` through
 * components. */
export interface DetailActions {
  /** Fire-and-forget: feedback is the live-region text plus a local ~1.5s confirmation. */
  copy(text: string, message: string): void;
  /** Separate from `copy`: these are not clipboard outcomes. */
  announce(text: string): void;
  /** `pinned` is required so a forgotten call site is a type error. `fallbackSha` carries
   * `entry.untrackedSha` to `editor.openDiff`'s retry. */
  openInEditor(params: {
    sha: string;
    path: string;
    originalPath: string | undefined;
    parentIndex: number;
    pinned: boolean;
    fallbackSha?: string;
  }): Promise<void>;
  /** The outcome is returned so the caller can announce silent failures. `parentIndex` is
   * optional: a collapsed row has none (host default is parent 0). */
  openAllChanges(params: {
    sha: string;
    parentIndex?: number;
  }): Promise<{ opened: number; failed: number; mode: 'multiDiff' | 'tabs' }>;
  /** No caller; kept to match the `editor.goToFile` contract. */
  goToFile(params: { rev: string; path: string; line: number }): Promise<GoToFileOutcome>;
  /** The renderer names the PR by number; the host composes the URL. */
  openChangeRequest(params: { number: number }): Promise<void>;
  /** The URL is untrusted renderer text, unlike `openChangeRequest`, so each host validates
   * its shape. */
  openExternalLink(url: string): Promise<void>;
  /** `revealed: false` is a real answer (no pinned graph tab, or repo unknown to this
   * window); callers announce it. */
  revealInGraph(params: { sha: string }): Promise<{ revealed: boolean }>;
}

/** A plain sink, not a `DetailState`: the two live regions each expose one method. */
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
