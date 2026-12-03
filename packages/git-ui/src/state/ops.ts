import { canRunOp } from '@kira/git-core';
import type {
  AutoFetchStatus,
  CheckoutPreflight,
  HeadState,
  InProgressOperation,
  OpErrorKind,
  OpRequest,
  OpResult,
  PullPreflight,
  PullStrategy,
  PullStrategySource,
  PushPreflight,
  RefRow,
  RemoteOpKind,
  RemoteOpParams,
  RemoteOpResult,
  RemoteProgress,
  StashBranchPreflight,
  StashEntry,
  StatusSummary,
} from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { joinSentences, t } from '@theme/i18n';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { errorText } from '@workbench/bridge/codedError';
import { type Ref, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { stashLabel } from '../lib/stashListModel.ts';
import { composeFailureNotice, type FailureNotice } from './failureNotice.ts';
import { isCancelledTransport } from './isCancelled.ts';
import {
  composeAutoDetachAnnouncement,
  composeAutoFetchStoppedAnnouncement,
  composeAutoStashAnnouncement,
  composeCheckoutAnnouncement,
  composeOpFailureAnnouncement,
  composeStashAnnouncement,
  composeStashPushAnnouncement,
  createAnnouncementRef,
  type OpAction,
  type OpFailureError,
  opFailedTitle,
  stashRef,
} from './liveAnnouncements.ts';
import { createPendingSlot } from './pendingSlot.ts';
import type { RefsState } from './refs.ts';
import { RepoScopedReload } from './repoScopedReload.ts';
import type { RepoSettingsState } from './repoSettings.ts';

/** The subset of `OpResult` and `RemoteOpResult` the `stashAndCarry` route reads. */
interface CarryMiddleResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

/** Confirmed `ForcePushDialog.vue` route: `plain` is `--force`, else `--force-with-lease
 * --force-if-includes`; `confirmToken` is the typed branch name when
 * `PushPreflight.protectedBy` was set. */
export interface ForcePushRoute {
  readonly plain: boolean;
  readonly confirmToken: string | undefined;
}

/** `ForcePushDialog.vue`'s pending state: its preflight, plus the remote and branch needed again
 * for `RemoteOpParams`. */
export interface PendingForcePush {
  readonly remote: string;
  readonly branch: string;
  readonly preflight: PushPreflight;
}

/** Resolved pull strategy and provenance for the toolbar picker, kept after the op as a record
 * of what ran. */
export interface PullStrategyInfo {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
}

/** Route for a confirmed `blockedByTracked` checkout: discard local changes, or (when
 * `preflight.routes` lists it) stash first and pop afterward. */
export type CheckoutRoute = { readonly kind: 'discard' } | { readonly kind: 'stashAndCarry' };

/** `PostCheckoutPullDialog.vue`'s pending state: what it renders and needs to run the pull
 * without a second lookup. */
export interface PostCheckoutPullPrompt {
  readonly branch: string;
  readonly remote: string;
  readonly upstreamShortName: string;
  readonly behind: number;
}

/** `RefRow.upstream` is a remote ref or a local branch (`refs/heads/<name>`); only the first has
 * a remote, so `undefined` for the second is deliberate. */
export function remoteFromUpstreamRef(upstreamRef: string | undefined): string | undefined {
  if (upstreamRef === undefined) return undefined;
  const match = /^refs\/remotes\/([^/]+)\//.exec(upstreamRef);
  return match?.[1];
}

/** One method per user action: pre-flight, confirm (hazard only), run, refresh and announce;
 * every method no-ops while `busy`. */
export class OpsState {
  readonly busy: ShallowRef<boolean> = shallowRef(false);
  readonly statusSummary: ShallowRef<StatusSummary | undefined> = shallowRef(undefined);
  readonly autoFetch: ShallowRef<AutoFetchStatus | null> = shallowRef(null);
  /** Latest failure for the visible banner; cleared when a later op settles OK. */
  readonly lastFailure: ShallowRef<FailureNotice | undefined> = shallowRef(undefined);
  readonly announcement: Ref<string> = createAnnouncementRef();

  // Each slot backs one confirm dialog; `pendingX` stays the public ref a dialog watches.
  readonly #checkoutSlot = createPendingSlot<CheckoutPreflight, CheckoutRoute | null>();
  readonly pendingCheckout = this.#checkoutSlot.pending;

  // Remote ops stay beside `#runSimple`: cancellation and progress differ, and merging would burden
  // the local path.

  /** The `RemoteOpKind` running against this repo; toolbar progress and cancel key off this, not
   * `busy` (also true for local ops). */
  readonly activeRemoteOp: ShallowRef<RemoteOpKind | undefined> = shallowRef(undefined);
  /** Latest throttled `remote.progress`; `undefined` before the first chunk (a small op may emit
   * none). */
  readonly remoteProgress: ShallowRef<RemoteProgress | undefined> = shallowRef(undefined);
  readonly #forcePushSlot = createPendingSlot<PendingForcePush, ForcePushRoute | null>();
  readonly pendingForcePush = this.#forcePushSlot.pending;
  readonly pullStrategy: ShallowRef<PullStrategyInfo | undefined> = shallowRef(undefined);
  /** `runPull` confirm step for `dirtyNonFastForward`: `PullPreflight.routes` offers only
   * `"stashAndCarry"`, so `resolvePullDialog`'s boolean says whether to take it. */
  readonly pendingPull: ShallowRef<PullPreflight | undefined> = shallowRef(undefined);
  readonly pendingPostCheckoutPull: ShallowRef<PostCheckoutPullPrompt | undefined> =
    shallowRef(undefined);

  readonly #bridge: BridgeClient;
  readonly #refs: RefsState;
  /** `kiraSpace.checkout.autoStash` read point; required, since omitting it would pin the schema
   * default and ignore the user's opt-out. */
  readonly #repoSettings: RepoSettingsState;
  readonly #repo: RepoScopedReload;
  #resolvePull: ((proceed: boolean) => void) | undefined;
  #resolvePostCheckoutPull: ((proceed: boolean) => void) | undefined;
  readonly #unsubscribeProgress: () => void;
  readonly #unsubscribeAutoFetch: () => void;
  /** The server runs one goroutine per request, so two quick `refreshStatus` calls can reply out
   * of order. */
  readonly #statusRequest = createLatestRequest<StatusSummary>(isCancelledTransport);

  constructor(bridge: BridgeClient, refs: RefsState, repoSettings: RepoSettingsState) {
    this.#bridge = bridge;
    this.#refs = refs;
    this.#repoSettings = repoSettings;
    // Any change (ref write or worktree/index touch) can move `inProgress`, `dirtyPaths` or
    // ahead/behind: refreshes on both event kinds, unlike `RefsState`.
    this.#repo = new RepoScopedReload(bridge, 'gitOps', {
      onChanged: () => {
        this.#repo.fireAndForget(() => this.refreshStatus());
      },
    });
    this.#unsubscribeProgress = bridge.on('remote.progress', (event) => {
      if (this.#repo.repoId !== event.repoId || this.activeRemoteOp.value === undefined) return;
      this.remoteProgress.value = event;
    });
    this.#unsubscribeAutoFetch = bridge.on('autoFetch.changed', (event) => {
      if (this.#repo.repoId !== event.repoId) return;
      this.#setAutoFetch(event.autoFetch);
    });
  }

  setRepoId(repoId: string | undefined): void {
    this.#repo.setRepoId(repoId);
    this.activeRemoteOp.value = undefined;
    this.remoteProgress.value = undefined;
    this.pullStrategy.value = undefined;
    // Abandon confirm dialogs on repo switch, or the old dialog stays over the new repo with `busy`
    // stuck.
    this.#abandonPending();
    this.autoFetch.value = null;
    this.lastFailure.value = undefined;
    if (repoId === undefined) {
      this.statusSummary.value = undefined;
      return;
    }
    this.#repo.fireAndForget(() => this.refreshStatus());
  }

  #abandonPending(): void {
    this.#checkoutSlot.abandon(null);
    this.#forcePushSlot.abandon(null);
    this.resolvePullDialog(false);
    this.resolvePostCheckoutPullDialog(false);
  }

  /** Gate for every dialog and menu entry's disabled state; never re-derived in a component. */
  canRun(kind: OpRequest['kind']): boolean {
    return canRunOp(this.statusSummary.value?.inProgress ?? null, kind);
  }

  async refreshStatus(): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    const outcome = await this.#statusRequest.run(
      (signal) => this.#bridge.request('status.get', { repoId }, signal),
      () => this.#repo.repoId === repoId,
    );
    if (outcome.status === 'ok') {
      this.statusSummary.value = outcome.value;
      this.#setAutoFetch(outcome.value.autoFetch ?? null);
    } else if (outcome.status === 'error') throw new Error(outcome.message);
  }

  /** Announces only the running to stopped transition, never a repeating status refresh. */
  #setAutoFetch(next: AutoFetchStatus | null): void {
    const was = this.autoFetch.value;
    this.autoFetch.value = next;
    if (next !== null && was === null) {
      this.announcement.value = composeAutoFetchStoppedAnnouncement(next.kind);
    }
  }

  /** "Review branch changes" from either ref menu: a read, not an op, so it skips `#runSimple`. */
  async openReview(branch: string): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    await this.#bridge.request('review.open', { repoId, branch });
  }

  /** Routing in order: an `inProgressOperation` blocker opens the dialog; `'detachHere'`
   * detaches; `'autoStash'` runs only when `kiraSpace.checkout.autoStash` is on, else the
   * dialog. */
  #resolveAutoCheckoutRoute(
    preflight: CheckoutPreflight,
    requestedMode: 'switch' | 'detach',
  ): { readonly mode: 'switch' | 'detach'; readonly autoStash: boolean } | null {
    if (preflight.verdict !== 'blocked') return null;
    if (preflight.blockers.some((b) => b.kind === 'inProgressOperation')) return null;
    const hasDetachHere = preflight.routes.includes('detachHere');
    const hasAutoStash = preflight.routes.includes('autoStash');
    if (hasDetachHere && hasAutoStash) return { mode: 'detach', autoStash: true };
    if (hasDetachHere) return { mode: 'detach', autoStash: false };
    const autoStashSetting = this.#repoSettings.settings.value['kiraSpace.checkout.autoStash'];
    if (hasAutoStash && autoStashSetting) return { mode: requestedMode, autoStash: true };
    return null;
  }

  #blockedPathCount(preflight: CheckoutPreflight): number {
    let n = 0;
    for (const b of preflight.blockers) {
      if (b.kind === 'blockedByTracked' || b.kind === 'blockedByUntracked') n += b.paths.length;
    }
    return n;
  }

  async runCheckout(target: string, mode: 'switch' | 'detach'): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return;
    this.busy.value = true;
    // Capture before any write so the post-checkout pull prompt sees ahead/behind as before the
    // switch; `track` is stale until `repo.changed` reloads.
    const targetTrack = this.#refs.branches.value.find((b) => b.shortName === target)?.track;
    // Set where a switch-mode checkout lands on `target` as a branch; never a detach, never
    // `stashAndCarry`.
    let landedOnBranch = false;
    try {
      const preflight = await this.#bridge.request('preflight.checkout', { repoId, target, mode });
      const auto = this.#resolveAutoCheckoutRoute(preflight, mode);
      if (auto !== null) {
        const fromBranch = this.#refs.currentBranchName.value;
        const worktreePath = preflight.blockers.find(
          (b) => b.kind === 'worktreeConflict',
        )?.worktreePath;
        const result = await this.#bridge.request('op.run', {
          repoId,
          op: {
            kind: 'checkout',
            target,
            mode: auto.mode,
            discardLocalChanges: false,
            autoStash: auto.autoStash,
          },
        });
        this.#applyResult(repoId, result);
        if (!result.ok) {
          this.#fail('checkout', result.error, true);
          return;
        }
        landedOnBranch = auto.mode === 'switch';
        const parts: string[] = [];
        if (auto.autoStash && fromBranch !== undefined) {
          parts.push(composeAutoStashAnnouncement(this.#blockedPathCount(preflight), fromBranch));
        }
        if (auto.mode === 'detach' && mode !== 'detach' && worktreePath !== undefined) {
          parts.push(composeAutoDetachAnnouncement(target, worktreePath));
        }
        this.announcement.value =
          parts.length > 0
            ? joinSentences(...parts)
            : composeCheckoutAnnouncement(preflight, target);
        return;
      }

      let discardLocalChanges = false;
      if (preflight.verdict === 'blocked') {
        const route = await this.#checkoutSlot.ask(preflight);
        // The active repo can change while the dialog is open (e.g. "Open in graph"), so
        // `#applyResult` would hit the wrong one: abandon the route.
        if (this.#repo.repoId !== repoId) return;
        if (route === null) {
          this.announcement.value = t('git.op.cancelled.checkout.announce');
          return;
        }
        if (route.kind === 'stashAndCarry') {
          // `discardLocalChanges: false` since the stash push clears the tree; inline to share this
          // call's `busy` hold.
          await this.#stashAndCarry(
            repoId,
            () =>
              this.#bridge.request('op.run', {
                repoId,
                op: {
                  kind: 'checkout',
                  target,
                  mode,
                  discardLocalChanges: false,
                  autoStash: false,
                },
              }),
            'checkout',
            () =>
              t('git.op.checkout.announce', {
                where: mode === 'detach' ? t('git.op.detachedTarget.label', { target }) : target,
              }),
          );
          return;
        }
        discardLocalChanges = true;
      }
      const result = await this.#bridge.request('op.run', {
        repoId,
        op: { kind: 'checkout', target, mode, discardLocalChanges, autoStash: false },
      });
      this.#applyResult(repoId, result);
      if (result.ok) this.announcement.value = composeCheckoutAnnouncement(preflight, target);
      else this.#fail('checkout', result.error, true);
      landedOnBranch = result.ok && mode === 'switch';
    } catch (error) {
      this.#announceRejection('checkout', error);
    } finally {
      this.busy.value = false;
    }
    if (landedOnBranch) await this.#maybePromptPostCheckoutPull(target, targetTrack);
  }

  /** Offers pull after checking out an advanced branch, once `runCheckout` releases `busy`;
   * remote comes from the branch's `upstream`, not `defaultRemote`. */
  async #maybePromptPostCheckoutPull(
    target: string,
    targetTrack: RefRow['track'] | undefined,
  ): Promise<void> {
    if (targetTrack === undefined || targetTrack === 'gone' || targetTrack.behind <= 0) return;
    const upstreamRef = this.#refs.branches.value.find((b) => b.shortName === target)?.upstream;
    const remote = remoteFromUpstreamRef(upstreamRef);
    if (remote === undefined || upstreamRef === undefined) return;
    const proceed = await this.#confirmPostCheckoutPull({
      branch: target,
      remote,
      upstreamShortName: upstreamRef.replace(/^refs\/remotes\//, ''),
      behind: targetTrack.behind,
    });
    // No repoId re-check: `runPull` re-validates with its own `this.#repo.repoId` capture.
    if (!proceed) return;
    await this.runPull(remote, target);
  }

  #confirmPostCheckoutPull(prompt: PostCheckoutPullPrompt): Promise<boolean> {
    this.pendingPostCheckoutPull.value = prompt;
    return new Promise((resolve) => {
      this.#resolvePostCheckoutPull = resolve;
    });
  }

  resolvePostCheckoutPullDialog(proceed: boolean): void {
    this.pendingPostCheckoutPull.value = undefined;
    const resolve = this.#resolvePostCheckoutPull;
    this.#resolvePostCheckoutPull = undefined;
    resolve?.(proceed);
  }

  resolveCheckoutDialog(route: CheckoutRoute | null): void {
    this.#checkoutSlot.resolve(route);
  }

  /** Git's `No local changes to save` exits 0, so only a before/after stash-count comparison
   * tells "stashed" from "nothing to stash". */
  async runStashPush(input: {
    readonly message: string | undefined;
    readonly includeUntracked: boolean;
    readonly keepIndex: boolean;
    readonly paths: readonly string[];
  }): Promise<OpResult> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return this.#failedResult(t('git.op.noRepository.error'));
    if (this.busy.value) {
      this.announcement.value = joinSentences(opFailedTitle('stash'), t('git.op.busy.error'));
      return this.#failedResult(t('git.op.busy.error'));
    }
    this.busy.value = true;
    try {
      const before = await this.#bridge.request('stash.list', { repoId });
      const result = await this.#bridge.request('op.run', {
        repoId,
        op: { kind: 'stashPush', ...input },
      });
      this.#applyResult(repoId, result);
      let pushed = true;
      if (result.ok) {
        const after = await this.#bridge.request('stash.list', { repoId });
        pushed = after.entries.length > before.entries.length;
      }
      if (result.ok) this.announcement.value = composeStashPushAnnouncement(pushed);
      else this.#fail('stash', result.error, true);
      return result;
    } catch (error) {
      this.#announceRejection('stash', error);
      return this.#failedResult(errorText(error));
    } finally {
      this.busy.value = false;
    }
  }

  /** `apply`: the stash survives any outcome; it accepts a raw sha, so no `stash@{index}`
   * re-verification. */
  async runStashApply(entry: StashEntry, restoreIndex = true): Promise<OpResult | undefined> {
    return this.#runStashPopLike('apply', entry, restoreIndex);
  }

  /** `pop` refuses a raw sha, so it addresses `stash@{index}`; the service re-verifies that
   * position before writing. */
  async runStashPop(entry: StashEntry, restoreIndex = true): Promise<OpResult | undefined> {
    return this.#runStashPopLike('pop', entry, restoreIndex);
  }

  async #runStashPopLike(
    verb: 'apply' | 'pop',
    entry: StashEntry,
    restoreIndex: boolean,
  ): Promise<OpResult | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return undefined;
    this.busy.value = true;
    try {
      const op: OpRequest =
        verb === 'apply'
          ? { kind: 'stashApply', sha: entry.sha, restoreIndex }
          : { kind: 'stashPop', sha: entry.sha, index: entry.index, restoreIndex };
      const result = await this.#bridge.request('op.run', { repoId, op });
      this.#applyResult(repoId, result);
      this.announcement.value = composeStashAnnouncement(
        verb,
        entry,
        result,
        this.#refs.currentBranchName.value ?? null,
      );
      if (!result.ok)
        this.#noteFailure(verb === 'apply' ? 'stashApply' : 'stashPop', result.error, true);
      return result;
    } catch (error) {
      this.#announceRejection(verb === 'apply' ? 'stashApply' : 'stashPop', error);
      return undefined;
    } finally {
      this.busy.value = false;
    }
  }

  /** No pre-flight exists for `stashDrop`, so like `tagDelete` it runs with no confirm dialog;
   * the announcement stands in. */
  async runStashDrop(entry: StashEntry): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'stashDrop', sha: entry.sha, index: entry.index },
      (ok) =>
        ok
          ? t('git.op.dropStash.body', { ref: stashRef(entry.index), message: entry.message })
          : undefined,
      'dropStash',
    );
  }

  /** `StashDialog.vue`'s branch mode: the live preflight it re-renders as the user types; a
   * read, not gated by `busy`. */
  async previewStashBranch(
    entry: StashEntry,
    name: string,
  ): Promise<StashBranchPreflight | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return undefined;
    return this.#bridge.request('preflight.stashBranch', {
      repoId,
      sha: entry.sha,
      branch: name,
    });
  }

  /** `stash branch` gets no pop prediction (clean by construction) but is non-atomic on mid-way
   * failure. */
  async runStashBranch(entry: StashEntry, name: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'stashBranch', branch: name, sha: entry.sha, index: entry.index },
      (ok) =>
        ok ? t('git.op.stashBranch.announce', { name, label: stashLabel(entry) }) : undefined,
      'stashBranch',
    );
  }

  async runWorktreeAdd(params: {
    readonly path: string;
    readonly mode: 'existingBranch' | 'newBranch' | 'detach';
    readonly branch: string | undefined;
    readonly startPoint: string | undefined;
  }): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'worktreeAdd', ...params },
      (ok) => (ok ? t('git.op.createWorktree.announce', { path: params.path }) : undefined),
      'createWorktree',
    );
  }

  /** `confirmToken` only for the dirty route; the server re-derives `force` from its own
   * preflight, refusing a stale claim. */
  async runWorktreeRemove(path: string, confirmToken?: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'worktreeRemove', path, force: confirmToken !== undefined, confirmToken },
      (ok) => (ok ? t('git.op.removeWorktree.announce', { path }) : undefined),
      'removeWorktree',
    );
  }

  /** `stashAndCarry` for `runCheckout`/`runPull`: push, middle op, pop; a conflicting pop keeps
   * the stash. `repoId` is re-checked after each await. */
  async #stashAndCarry(
    repoId: string,
    runMiddle: () => Promise<CarryMiddleResult>,
    action: OpAction,
    announceMiddleOk: () => string,
  ): Promise<void> {
    // An untracked-only tree prints "No local changes to save" and exits 0: compare entry counts,
    // or `entries[0]` is an unrelated stash.
    const beforePush = await this.#bridge.request('stash.list', { repoId });

    const pushResult = await this.#bridge.request('op.run', {
      repoId,
      op: {
        kind: 'stashPush',
        message: undefined,
        includeUntracked: false,
        keepIndex: false,
        paths: [],
      },
    });
    this.#applyResult(repoId, pushResult);
    if (!pushResult.ok) {
      this.#fail('stash', pushResult.error, true);
      return;
    }

    let middle: CarryMiddleResult;
    try {
      middle = await runMiddle();
    } catch (error) {
      this.#announceRejection(action, error, true);
      return;
    }
    // Same identity guard as `#applyResult`, which this write bypasses: a repo switch during
    // `runMiddle` must not land head/inProgress on another repo.
    if (this.#repo.repoId === repoId) {
      this.#refs.applyHead(middle.head);
      const current = this.statusSummary.value;
      if (current)
        this.statusSummary.value = { ...current, head: middle.head, inProgress: middle.inProgress };
    }
    if (!middle.ok) {
      this.#fail(action, middle.error, true, true);
      return;
    }

    const { entries } = await this.#bridge.request('stash.list', { repoId });
    const top = entries[0];
    if (top === undefined || entries.length <= beforePush.entries.length) {
      // `stashPush` was a no-op (clean tree, or untracked-only without `-u`): nothing to carry back
      // or pop.
      this.announcement.value = announceMiddleOk();
      return;
    }

    const popWith = (restoreIndex: boolean) =>
      this.#bridge.request('op.run', {
        repoId,
        op: { kind: 'stashPop', sha: top.sha, index: top.index, restoreIndex },
      });
    let popResult = await popWith(true);
    // The middle step moved HEAD, so staged changes may not apply as staged: retry the refused pop
    // once without the index and say so.
    let indexDropped = false;
    if (!popResult.ok && popResult.error?.kind === 'StashIndexConflict') {
      popResult = await popWith(false);
      indexDropped = popResult.ok;
    }
    this.#applyResult(repoId, popResult);
    if (popResult.ok) {
      this.announcement.value = indexDropped
        ? t('git.op.stashIndexNotRestored.body', { done: announceMiddleOk() })
        : announceMiddleOk();
    } else this.#fail('stashPop', popResult.error, true);
  }

  // Branch/tag mutations and in-progress op controls: no pre-flight; the input dialog is the
  // confirm step.

  async branchCreate(req: {
    readonly name: string;
    readonly startPoint: string;
    readonly checkout: boolean;
    readonly track: string | undefined;
  }): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'branchCreate', ...req },
      (ok) => (ok ? t('git.op.createBranch.announce', { name: req.name }) : undefined),
      'createBranch',
    );
  }

  async branchDelete(name: string, force: boolean): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'branchDelete', name, force },
      (ok) => (ok ? t('git.op.deleteBranch.announce', { name }) : undefined),
      'deleteBranch',
    );
  }

  async branchRename(from: string, to: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'branchRename', from, to },
      (ok) => (ok ? t('git.op.renameBranch.announce', { from, to }) : undefined),
      'renameBranch',
    );
  }

  async tagCreate(req: {
    readonly name: string;
    readonly target: string;
    readonly message: string | undefined;
    readonly force: boolean;
  }): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'tagCreate', ...req },
      (ok) => (ok ? t('git.op.createTag.announce', { name: req.name }) : undefined),
      'createTag',
    );
  }

  async tagDelete(name: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'tagDelete', name },
      (ok) => (ok ? t('git.op.deleteTag.announce', { name }) : undefined),
      'deleteTag',
    );
  }

  async tagPush(remote: string, names: readonly string[] | 'all'): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'tagPush', remote, names },
      (ok) =>
        ok
          ? names === 'all'
            ? t('git.op.pushAllTags.announce', { remote })
            : t('git.op.pushTag.announce', { names: names.join(', '), remote })
          : undefined,
      'pushTag',
    );
  }

  async tagDeleteRemote(remote: string, name: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'tagDeleteRemote', remote, name },
      (ok) => (ok ? t('git.op.deleteRemoteTag.announce', { name, remote }) : undefined),
      'deleteRemoteTag',
    );
  }

  async previewPullStrategy(branch: string): Promise<PullPreflight | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return undefined;
    return this.#bridge.request('remote.pullPreflight', { repoId, branch });
  }

  async runFetch(remote: string): Promise<void> {
    await this.#runRemote(
      {
        kind: 'fetch',
        remote,
        branch: undefined,
        setUpstream: false,
        prune: true,
        pruneTags: false,
        strategy: undefined,
        rebaseMerges: undefined,
        expectedRemoteTip: undefined,
        plainForce: undefined,
        confirmToken: undefined,
      },
      (result) => (result.ok ? t('git.op.fetched.announce', { remote }) : undefined),
      'fetch',
    );
  }

  /** `remote.pullPreflight` sets `pullStrategy` first so the toolbar shows what will run;
   * `explicitStrategy` wins but not the dirty-tree check; an override sends `rebaseMerges:
   * false`. */
  async runPull(remote: string, branch: string, explicitStrategy?: PullStrategy): Promise<void> {
    try {
      await this.#runPull(remote, branch, explicitStrategy);
    } catch (error) {
      this.#announceRejection('pull', error);
    }
  }

  async #runPull(remote: string, branch: string, explicitStrategy?: PullStrategy): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return;
    const preflight: PullPreflight = await this.#bridge.request('remote.pullPreflight', {
      repoId,
      branch,
    });
    if (this.#repo.repoId !== repoId) return;
    const strategy = explicitStrategy ?? preflight.strategy;
    const source: PullStrategySource =
      explicitStrategy !== undefined ? 'explicit' : preflight.source;
    this.pullStrategy.value = { strategy, source };
    const rebaseMerges = explicitStrategy === undefined ? preflight.rebaseMerges : false;

    if (preflight.blockers.length > 0) {
      const proceed = await this.#confirmPull(preflight);
      if (this.#repo.repoId !== repoId) return;
      if (!proceed) {
        this.announcement.value = t('git.op.cancelled.pull.announce');
        return;
      }
      if (this.busy.value) return; // another op started while the dialog was open
      this.busy.value = true;
      try {
        await this.#stashAndCarry(
          repoId,
          () =>
            this.#bridge.request('remote.run', {
              repoId,
              kind: 'pull',
              remote,
              branch,
              setUpstream: false,
              prune: false,
              pruneTags: false,
              strategy,
              rebaseMerges,
              expectedRemoteTip: undefined,
              plainForce: undefined,
              confirmToken: undefined,
            }),
          'pull',
          () => t('git.op.pulled.announce', { remote, branch, strategy }),
        );
      } finally {
        this.busy.value = false;
      }
      return;
    }

    await this.#runRemote(
      {
        kind: 'pull',
        remote,
        branch,
        setUpstream: false,
        prune: false,
        pruneTags: false,
        strategy,
        rebaseMerges,
        expectedRemoteTip: undefined,
        plainForce: undefined,
        confirmToken: undefined,
      },
      (result) =>
        result.ok ? t('git.op.pulled.announce', { remote, branch, strategy }) : undefined,
      'pull',
    );
  }

  #confirmPull(preflight: PullPreflight): Promise<boolean> {
    this.pendingPull.value = preflight;
    return new Promise((resolve) => {
      this.#resolvePull = resolve;
    });
  }

  resolvePullDialog(proceed: boolean): void {
    this.pendingPull.value = undefined;
    const resolve = this.#resolvePull;
    this.#resolvePull = undefined;
    resolve?.(proceed);
  }

  /** Plain push is never gated: no confirm, only the upstream question the preflight answers. */
  async runPush(remote: string, branch: string): Promise<void> {
    try {
      await this.#runPush(remote, branch);
    } catch (error) {
      this.#announceRejection('push', error);
    }
  }

  async #runPush(remote: string, branch: string): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return;
    const preflight: PushPreflight = await this.#bridge.request('remote.pushPreflight', {
      repoId,
      branch,
      remote,
    });
    if (this.#repo.repoId !== repoId) return;
    await this.#runRemote(
      {
        kind: 'push',
        remote,
        branch,
        setUpstream: preflight.wouldSetUpstream,
        prune: false,
        pruneTags: false,
        strategy: undefined,
        rebaseMerges: undefined,
        expectedRemoteTip: undefined,
        plainForce: undefined,
        confirmToken: undefined,
      },
      (result) => (result.ok ? t('git.op.pushed.announce', { branch, remote }) : undefined),
      'push',
    );
  }

  /** Preflight shows the remote tip it would overwrite, then the dialog; `expectedRemoteTip` is
   * compared host-side, so a change fails with `LeaseViolation`. */
  async runForcePush(remote: string, branch: string): Promise<void> {
    try {
      await this.#runForcePush(remote, branch);
    } catch (error) {
      this.#announceRejection('forcePush', error);
    }
  }

  async #runForcePush(remote: string, branch: string): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return;
    const preflight: PushPreflight = await this.#bridge.request('remote.pushPreflight', {
      repoId,
      branch,
      remote,
    });
    if (this.#repo.repoId !== repoId) return;
    const route = await this.#forcePushSlot.ask({ remote, branch, preflight });
    if (this.#repo.repoId !== repoId) return;
    if (route === null) {
      this.announcement.value = t('git.op.cancelled.forcePush.announce');
      return;
    }
    await this.#runRemote(
      {
        kind: 'forcePush',
        remote,
        branch,
        setUpstream: false,
        prune: false,
        pruneTags: false,
        strategy: undefined,
        rebaseMerges: undefined,
        expectedRemoteTip: preflight.remoteTip,
        plainForce: route.plain,
        confirmToken: route.confirmToken,
      },
      (result) => (result.ok ? t('git.op.forcePushed.announce', { branch, remote }) : undefined),
      'forcePush',
    );
  }

  resolveForcePushDialog(route: ForcePushRoute | null): void {
    this.#forcePushSlot.resolve(route);
  }

  /** `remote.cancel` returns `false` (never an error) when nothing was cancellable; `#runRemote`
   * unwinds when `remote.run` settles. */
  async cancelRemote(): Promise<boolean> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return false;
    const { cancelled } = await this.#bridge.request('remote.cancel', { repoId });
    return cancelled;
  }

  async #runRemote(
    op: Omit<RemoteOpParams, 'repoId'>,
    announceOk: (result: RemoteOpResult) => string | undefined,
    action: OpAction,
  ): Promise<RemoteOpResult | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined || this.busy.value) return undefined;
    this.busy.value = true;
    this.activeRemoteOp.value = op.kind;
    this.remoteProgress.value = undefined;
    try {
      const result = await this.#bridge.request('remote.run', { repoId, ...op });
      if (this.#repo.repoId !== repoId) return result;
      this.#applyRemoteResult(result);
      if (result.ok) this.announcement.value = announceOk(result) ?? t('common.done.status');
      else this.#fail(action, result.error, true);
      return result;
    } catch (error) {
      this.#announceRejection(action, error);
      return undefined;
    } finally {
      this.busy.value = false;
      this.activeRemoteOp.value = undefined;
      this.remoteProgress.value = undefined;
    }
  }

  /** Remote-op half of `#applyResult`: reconciles `head`/`inProgress` the same way (a
   * conflicting pull lands in the in-progress banner). */
  #applyRemoteResult(result: RemoteOpResult): void {
    if (result.ok) this.lastFailure.value = undefined;
    this.#refs.applyHead(result.head);
    const current = this.statusSummary.value;
    this.statusSummary.value = current
      ? { ...current, head: result.head, inProgress: result.inProgress }
      : {
          head: result.head,
          upstream: undefined,
          counts: { staged: 0, unstaged: 0, untracked: 0, unmerged: 0 },
          isClean: true,
          dirtyPaths: [],
          dirtyTruncated: false,
          inProgress: result.inProgress,
          autoFetch: null,
        };
  }

  /** A rejected request (reconnect race, socket drop, `E_GIT_UNAVAILABLE`) never becomes an
   * `OpResult` and callers fire-and-forget: announce, never rethrow; a local cancel stays
   * silent. */
  #announceRejection(action: OpAction, error: unknown, stashed = false): void {
    if (error instanceof TransportError && error.code === 'cancelled') return;
    const message = errorText(error);
    this.#fail(action, { kind: 'Unknown', message }, false, stashed);
  }

  /** Failure for the user: live-region text plus banner notice; `logged` says the Operations log
   * recorded it; a cancel announces without a banner. */
  #fail(
    action: OpAction,
    error: OpFailureError | undefined,
    logged: boolean,
    stashed = false,
  ): void {
    this.announcement.value = joinSentences(
      composeOpFailureAnnouncement(action, error),
      stashed && t('git.op.stashedNote.body'),
    );
    this.#noteFailure(action, error, logged);
  }

  #noteFailure(action: OpAction, error: OpFailureError | undefined, logged: boolean): void {
    if (error?.kind === 'Cancelled') return;
    this.lastFailure.value = composeFailureNotice(action, error, logged);
  }

  #failedResult(message: string): OpResult {
    return {
      ok: false,
      error: { kind: 'Unknown', message },
      head: this.#refs.head.value ?? { kind: 'unborn', name: '' },
      inProgress: this.statusSummary.value?.inProgress ?? null,
    };
  }

  async #runSimple(
    op: OpRequest,
    announceOk: (ok: true) => string | undefined,
    action: OpAction,
  ): Promise<OpResult> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return this.#failedResult(t('git.op.noRepository.error'));
    if (this.busy.value) {
      this.announcement.value = joinSentences(opFailedTitle(action), t('git.op.busy.error'));
      return this.#failedResult(t('git.op.busy.error'));
    }
    this.busy.value = true;
    try {
      const result = await this.#bridge.request('op.run', { repoId, op });
      this.#applyResult(repoId, result);
      if (result.ok) this.announcement.value = announceOk(true) ?? t('common.done.status');
      else this.#fail(action, result.error, true);
      return result;
    } catch (error) {
      this.#announceRejection(action, error);
      return this.#failedResult(errorText(error));
    } finally {
      this.busy.value = false;
    }
  }

  /** Synchronous half: applies `head`/`inProgress` before `repo.changed` reconciles; a stale
   * result would corrupt the displayed repo. */
  #applyResult(repoId: string, result: OpResult): void {
    if (this.#repo.repoId !== repoId) return;
    if (result.ok) this.lastFailure.value = undefined;
    this.#refs.applyHead(result.head);
    const current = this.statusSummary.value;
    this.statusSummary.value = current
      ? { ...current, head: result.head, inProgress: result.inProgress }
      : {
          head: result.head,
          upstream: undefined,
          counts: { staged: 0, unstaged: 0, untracked: 0, unmerged: 0 },
          isClean: true,
          dirtyPaths: [],
          dirtyTruncated: false,
          inProgress: result.inProgress,
          autoFetch: null,
        };
  }

  dispose(): void {
    this.#repo.dispose();
    this.#unsubscribeProgress();
    this.#unsubscribeAutoFetch();
    this.#statusRequest.abort();
    this.#abandonPending();
  }
}
