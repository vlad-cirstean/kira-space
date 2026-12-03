/**
 * The few methods this host answers itself instead of forwarding over the git stream. `transport.ts`
 * decides local or forward per request; this file supplies the local side, keyed by method name. An absent
 * key means forward, so a method a later contract version adds is forwarded, never silently dropped.
 *
 * Identity trap: `CodeRepo.ID` (`code_repos.id`, spoken by every native tab/workspace call) and
 * `gitclient.RepoSummary.RepoID` (spoken by `git-ui` and every `gitrpc` method) are never equal or
 * interchangeable. `gitRepoIdFor`/`codeRepoIdFor` are the only mapping, both over `codeReposState.records`,
 * returning `undefined` on a miss rather than guessing; exact because `RepoSummary.repoId` is stored from
 * the same `gitclient.Identify` call `repo.open` runs.
 */
import {
  findChangeInDetail as lookupChangeInDetail,
  mapLineAcrossDiff,
  shortSha,
} from '@kira/git-core';
import type {
  EventKey,
  EventPayload,
  FileChange,
  ParamsOf,
  RequestKey,
  ResultOf,
  ReviewSessionSnapshot,
  ServerAppInitResult,
  Transport,
} from '@kira/git-ipc';
import { copyText } from '@workbench/behaviour/clipboard';
import { nextTick } from 'vue';
import { control } from '../../bridge/control';
import { useCodeReposStore } from '../../state/coderepos';
import { useLayoutStore } from '../../state/layout';
import {
  openRepoCommitDiffTab,
  openRepoDiffTab,
  openRepoFileTab,
  openRepoMultiDiffTab,
  openRepoReviewDiffTab,
} from '../../state/repoTabs';
import { useTabsStore } from '../../state/tabs';
import { useRepoPanelTabStore } from '../state/panelTab';
import { loadReviewSession, pinnedGraphTabId, saveReviewSession } from './reviewSession';

// `review.open` cold-mount hand-off. The local event bus reaches only an existing `transport.on('review.target')`
// subscriber, but a first activation of the Review segment mounts ReviewView.vue after this synchronous
// handler returned (the segment switch re-renders next tick), so the emitted event would be dropped.
// RepoReviewView.vue consumes this once as `MountOptions.target`, like `panelView.ts`'s `#pendingUiAction` for the graph.
const pendingReviewTargetByCodeRepoId = new Map<string, { repoId: string; branch: string }>();

/** Consumed once — a later mount of the same segment (switch to Files and back, no new
 *  review.open in between) starts on whatever branch ReviewView.vue was already showing, which is
 *  its own state (`state/review.ts`) to keep, not a second stale target this would otherwise keep
 *  handing back. */
export function takePendingReviewTarget(
  codeRepoId: string,
): { repoId: string; branch: string } | null {
  const target = pendingReviewTargetByCodeRepoId.get(codeRepoId) ?? null;
  pendingReviewTargetByCodeRepoId.delete(codeRepoId);
  return target;
}

// The blame annotation's "Open Blame Commit in Graph" hits the same race: a repo-file tab can be active
// before the pinned graph tab mounted, so `ui.action` emitted on the transport would have no listener.
// Stashed here like `pendingReviewTargetByCodeRepoId`, consumed once by `RepoGraphView.vue`'s mount as
// `MountOptions.pendingUiAction`. The review row's "Open in graph" (`graph.revealCommit`) shares this stash.
const pendingBlameRevealByCodeRepoId = new Map<string, { repoId: string; sha: string }>();

function stashPendingBlameReveal(
  codeRepoId: string,
  target: { repoId: string; sha: string },
): void {
  pendingBlameRevealByCodeRepoId.set(codeRepoId, target);
}

/** Consumed once — a later remount of the graph tab (switch away and back, no new reveal in
 *  between) starts wherever the graph already was, not replaying a stale target. */
export function takePendingBlameReveal(codeRepoId: string): { repoId: string; sha: string } | null {
  const target = pendingBlameRevealByCodeRepoId.get(codeRepoId) ?? null;
  pendingBlameRevealByCodeRepoId.delete(codeRepoId);
  return target;
}

/** Workspace close: a stashed target must not replay into a later workspace on the same repo. */
export function clearPendingTargets(codeRepoId: string): void {
  pendingReviewTargetByCodeRepoId.delete(codeRepoId);
  pendingBlameRevealByCodeRepoId.delete(codeRepoId);
}

/** git's well-known empty-tree object id: `<sha>:<path>` against it always resolves to `file.read`'s
 *  `{kind: 'missing'}` (the path never existed in an empty tree), the rendering a root commit's added file
 *  needs on its left side. Used instead of a `null` left revision so `repoDiffTabStateSchema`'s
 *  `left === null` stays reserved for HEAD-vs-worktree: a commit diff always supplies a real left revision. */
const EMPTY_TREE_SHA = '4b825dc642cb6eb9a060e54bf8d69288fbee4904';

/** `code_repos.id` -> the git `repoId` git-ui and every `gitrpc` method actually speak, or
 *  `undefined` if this app has no record of that repository (never guessed). */
export function gitRepoIdFor(codeRepoId: string): string | undefined {
  return useCodeReposStore().codeRepoRecord(codeRepoId)?.repoId;
}

/** The reverse of `gitRepoIdFor` — a git `repoId` (from an inbound `editor.*` request's own
 *  params) back to the `code_repos.id` every native tab/workspace call needs, or `undefined`. */
function codeRepoIdFor(gitRepoId: string): string | undefined {
  return useCodeReposStore().records.find((r) => r.repoId === gitRepoId)?.id;
}

// The Go server's real app.init result is only `ServerAppInitResult`'s fields (handlers.go's
// handleAppInit); the client-visible `Contract['app.init']['result']` drops `serverVersion`.

async function findChangeInDetail(
  remoteRequest: Transport['request'],
  gitRepoId: string,
  sha: string,
  path: string,
  parentIndex: number | undefined,
  signal: AbortSignal | undefined,
): Promise<{ readonly change: FileChange; readonly baseSha: string | null } | undefined> {
  const detail = await remoteRequest(
    'commit.detail',
    { repoId: gitRepoId, sha, parentIndex },
    signal,
  );
  return lookupChangeInDetail(detail, path);
}

export interface HostHandlersDeps {
  /** The underlying git-stream transport's own `request` — the one seam this file needs to reach
   *  the Go server for `app.init`'s base fields and `editor.openDiff`'s `commit.detail` lookup.
   *  Never the split `Transport` `transport.ts` builds around this file (that would be circular);
   *  `transport.ts` constructs the remote client first and passes its `request` in here. */
  readonly remoteRequest: Transport['request'];
  /** This transport's repo workspace (`code_repos.id`, never the git repoId), so `repo.list`'s
   *  `activeRepoId` reports which repository this mounted graph is for (one transport per workspace). */
  readonly codeRepoId: string;
  /** This transport's local event emitter; `review.open`'s handler pushes an event with no caller
   *  knowing whether anything listened. Typed `boolean` like `transport.ts`'s `local.emit`, so
   *  `graph.revealCommit` can choose "delivered live" or "stash for the next cold mount". */
  readonly emitLocal: <K extends EventKey>(method: K, payload: EventPayload<K>) => boolean;
}

type HostHandler<K extends RequestKey> = (
  params: ParamsOf<K>,
  signal?: AbortSignal,
) => Promise<ResultOf<K>>;

/** Partial, not total (unlike `ServerHandlers`) — an absent key here means "forward", the correct
 *  default for a method this file has simply never heard of, never a silently dropped one. */
export type HostHandlers = Partial<{ [K in RequestKey]: HostHandler<K> }>;

export function createHostHandlers(deps: HostHandlersDeps): HostHandlers {
  return {
    'app.init': async (_params, signal) => {
      const server = (await deps.remoteRequest(
        'app.init',
        {},
        signal,
      )) as unknown as ServerAppInitResult;
      return {
        git: server.git,
        dateFormat: server.dateFormat,
      };
    },

    // One transport is bound to one repo workspace, so there is no multi-root ambiguity. Returning every
    // imported repo made `App.vue`'s bootstrap() candidates loop (first that opens, never reading
    // `activeRepoId`) open the first-imported repo, so the graph looked stuck on it when a different repo's
    // tab first mounted. Scoping candidates to this repo makes the loop open the right one.
    'repo.list': async () => {
      const own = useCodeReposStore().codeRepoRecord(deps.codeRepoId);
      const candidates = own ? [{ path: own.root, label: own.name }] : [];
      return { candidates, activeRepoId: gitRepoIdFor(deps.codeRepoId) ?? null };
    },

    // Extends repo-diff (revision pair) rather than forking it; `editor.openAllChanges` shares this composition per file.
    'editor.openDiff': async (params, signal) => {
      const { repoId: gitRepoId, sha, path, parentIndex, pinned, fallbackSha } = params;
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        throw new Error(`hostHandlers: editor.openDiff: unknown git repoId ${gitRepoId}`);
      }
      let found = await findChangeInDetail(
        deps.remoteRequest,
        gitRepoId,
        sha,
        path,
        parentIndex,
        signal,
      );
      let effectiveSha = sha;
      if (!found && fallbackSha !== undefined) {
        found = await findChangeInDetail(
          deps.remoteRequest,
          gitRepoId,
          fallbackSha,
          path,
          parentIndex,
          signal,
        );
        effectiveSha = fallbackSha;
      }
      if (!found) {
        throw new Error(
          `hostHandlers: editor.openDiff: ${path} is not one of commit ${sha}'s changed files`,
        );
      }
      const leftRev = found.baseSha ?? EMPTY_TREE_SHA;
      const leftLabel = found.baseSha ? shortSha(found.baseSha) : 'empty tree';
      const rightLabel = shortSha(effectiveSha);
      // Preview/permanent split: `pinned:false` is the default preview slot; only an explicit true pins.
      openRepoCommitDiffTab(
        codeRepoId,
        path,
        leftRev,
        effectiveSha,
        { left: leftLabel, right: rightLabel },
        pinned === true,
      );
      return {};
    },

    // One `repo-multi-diff` tab (the multi-file diff view) rather than N tabs. `mode: 'tabs'` stays:
    // `detailActions.ts`'s result shape means "opened via tabs, not a native multi-diff editor", still
    // true (one Kira tab, not N).
    'editor.openAllChanges': async (params, signal) => {
      const { repoId: gitRepoId, sha, parentIndex } = params;
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        return { opened: 0, failed: 0, mode: 'tabs' };
      }
      const detail = await deps.remoteRequest(
        'commit.detail',
        { repoId: gitRepoId, sha, parentIndex },
        signal,
      );
      const baseSha = detail.parents[detail.parentIndex] ?? null;
      const leftRev = baseSha ?? EMPTY_TREE_SHA;
      const leftLabel = baseSha ? shortSha(baseSha) : 'empty tree';
      const rightLabel = shortSha(sha);
      openRepoMultiDiffTab(
        codeRepoId,
        detail.files.map((change) => change.path),
        leftRev,
        sha,
        { left: leftLabel, right: rightLabel },
      );
      return { opened: detail.files.length, failed: 0, mode: 'tabs' };
    },

    // Same comparison as the commit diff: no revision fields, no new code path.
    'editor.openWorkingDiff': async (params) => {
      const { repoId: gitRepoId, path } = params;
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        throw new Error(`hostHandlers: editor.openWorkingDiff: unknown git repoId ${gitRepoId}`);
      }
      openRepoDiffTab(codeRepoId, path);
      return {};
    },

    'clipboard.write': async ({ text }) => {
      await copyText(text);
      return {};
    },

    // The review sidebar's diff request: a two-revision comparison. `right` is always `branchTip`, `left`
    // is `leftRev` (merge base in range mode, the file's `reviewedAtSha` in sinceReview mode). No
    // `status`/`originalPath` special-casing as the extension handler needs: `file.read` answers
    // `{kind: 'missing'}` for a path absent at a revision (added file's left, deleted file's right), and
    // RepoDiffView.vue's `toDiffSide` renders that as empty, so a deleted file diffs as pure read-only
    // deletions. (A renamed file's left read against the new `path` shares `openRepoCommitDiffTab`'s gap.)
    'editor.openRangeDiff': async (params) => {
      const { repoId: gitRepoId, branch, branchTip, leftRev, leftLabel, path, pinned } = params;
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        throw new Error(`hostHandlers: editor.openRangeDiff: unknown git repoId ${gitRepoId}`);
      }
      openRepoReviewDiffTab(
        codeRepoId,
        path,
        leftRev,
        branchTip,
        { left: leftLabel, right: branch },
        { branch, branchTip, leftLabel },
        pinned === true,
      );
      return {};
    },

    // The panel webview's entry point: reveal the review tab on this branch. `repo/state/search.ts` is
    // the native precedent for the active panel segment (Files/Search); Review has its own top-level `tab`
    // there (`repoPanelTab`/`setRepoPanelTab`), flat not per-repo since GitPanel.vue is one persistent
    // instance across workspaces. Always ensures the panel is visible: "Review branch changes" doing
    // nothing in a collapsed panel would be worse than no affordance.
    'review.open': async ({ repoId: gitRepoId, branch }) => {
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        throw new Error(`hostHandlers: review.open: unknown git repoId ${gitRepoId}`);
      }
      useRepoPanelTabStore().setRepoPanelTab('review');
      const layoutStore = useLayoutStore();
      if (!layoutStore.panel.project.visible) layoutStore.toggleProjectPanel();
      // Stash only when no mounted review view heard it; the cold mount consumes it.
      if (!deps.emitLocal('review.target', { repoId: gitRepoId, branch })) {
        pendingReviewTargetByCodeRepoId.set(codeRepoId, { repoId: gitRepoId, branch });
      }
      return {};
    },

    // The review row's "Open in graph". Emit live first, stash only if nothing listened: stashing
    // unconditionally left a pending entry no mount consumed, replaying a stale target on the graph
    // tab's next remount. `revealed: false` for a codeRepoId or graph-tab miss is a real answer the caller announces.
    'graph.revealCommit': async ({ repoId: gitRepoId, sha }) => {
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) return { revealed: false };
      const graphTabId = pinnedGraphTabId(codeRepoId);
      if (!graphTabId) return { revealed: false };
      const target = { repoId: gitRepoId, sha };
      useTabsStore().activateTab(graphTabId);
      // Reveal after the kept graph is shown: a hidden grid (display:none) cannot scroll.
      await nextTick();
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      if (!deps.emitLocal('ui.action', { action: 'revealCommit', target })) {
        stashPendingBlameReveal(codeRepoId, target);
      }
      return { revealed: true };
    },

    // Answered inside this host, never reaching Go: the durable half of "back to branch selection",
    // through the pinned repo-graph tab's state (`repo/git/reviewSession.ts`). A codeRepoId miss (repo not
    // open in this window) is a silent no-op for save and answers `session: null` for load, as `reviewSession.ts`.
    'review.session.save': async ({ repoId: gitRepoId, session }) => {
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId !== undefined) saveReviewSession(codeRepoId, session);
      return {};
    },
    'review.session.load': async ({ repoId: gitRepoId }) => {
      const codeRepoId = codeRepoIdFor(gitRepoId);
      const session = codeRepoId === undefined ? null : loadReviewSession(codeRepoId);
      return { session: session as ReviewSessionSnapshot | null };
    },

    // Requests `changeRequest.browserUrl` over the git socket, then hands a non-null URL to
    // `GitHostService.OpenChangeRequestURL`, the one Go-side path that opens the OS browser. A null url
    // (host off, or no remote on a known code host) is a silent no-op: the caller gated the button on this lookup.
    'changeRequest.openExternal': async ({ repoId, number }, signal) => {
      const result = await deps.remoteRequest(
        'changeRequest.browserUrl',
        { repoId, number },
        signal,
      );
      if (result.url !== null) await control.gitHostOpenChangeRequestUrl(result.url);
      return {};
    },

    // linkify.ts's message-body URL, opened via `LinkService.OpenExternal`, the same one Go-side OS-browser
    // path as `changeRequest.openExternal`. The URL is untrusted renderer-visible content (the commit
    // message), so Go validates its shape, not a known-host allowlist. Answered here (no repoId, no socket
    // round trip); Go's gitrpc has no case for it.
    'link.openExternal': async ({ url }) => {
      await control.openExternal(url);
      return {};
    },

    // file.goToTarget (Go-served) already resolves the live-vs-historical decision;
    // this handler only composes its three outcomes onto the tab helpers this file already
    // imports. `mapLineAcrossDiff` is `goToFile.ts`'s own algorithm — reused verbatim,
    // never re-derived.
    'editor.goToFile': async (params, signal) => {
      const { repoId: gitRepoId, rev, path, line } = params;
      const codeRepoId = codeRepoIdFor(gitRepoId);
      if (codeRepoId === undefined) {
        throw new Error(`hostHandlers: editor.goToFile: unknown git repoId ${gitRepoId}`);
      }
      const target = await deps.remoteRequest(
        'file.goToTarget',
        { repoId: gitRepoId, rev, path },
        signal,
      );
      switch (target.kind) {
        case 'live': {
          const finalLine =
            target.hunks !== null ? mapLineAcrossDiff(target.hunks, line, 'old') : line;
          openRepoFileTab(codeRepoId, path, { preview: true, reveal: { line: finalLine } });
          return { kind: 'liveFile', path, line: finalLine };
        }
        case 'historical': {
          openRepoFileTab(codeRepoId, target.path, {
            preview: true,
            rev: target.rev,
            reveal: { line },
          });
          return { kind: 'virtualBlob', path: target.path, rev: target.rev, line };
        }
        case 'unavailable':
          return target;
      }
    },
  };
}
