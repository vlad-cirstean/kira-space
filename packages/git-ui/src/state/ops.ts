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

/** The common subset of `OpResult` and `RemoteOpResult` the `stashAndCarry` route reads —
 *  `checkout` and `pull` return different result shapes (`updates`), but both carry exactly this much, which is all `#stashAndCarry` needs from
 *  whichever one its caller ran. */
interface CarryMiddleResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

/** Route a confirmed `ForcePushDialog.vue` takes. `plain: true` is plain `--force`; `plain: false`
 *  is `--force-with-lease --force-if-includes`. `confirmToken` is the typed branch name, present
 *  only when `PushPreflight.protectedBy` was non-null; the host re-verifies it. */
export interface ForcePushRoute {
  readonly plain: boolean;
  readonly confirmToken: string | undefined;
}

/** `ForcePushDialog.vue`'s own pending state: the preflight it renders from, plus which remote
 *  and branch it was opened for (both already known by the caller, but the dialog needs them
 *  again to build the eventual `RemoteOpParams`). */
export interface PendingForcePush {
  readonly remote: string;
  readonly branch: string;
  readonly preflight: PushPreflight;
}

/** Resolved pull strategy and provenance for the toolbar picker. Set as soon as known (preflight or
 *  explicit override) and kept after the op finishes as a record of what ran. */
export interface PullStrategyInfo {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
}

/** Route for a confirmed `blockedByTracked` checkout: discard local changes, or (when `preflight.routes`
 *  lists it) stash first and pop afterward. The dialog opens only for `"blocked"`. */
export type CheckoutRoute = { readonly kind: 'discard' } | { readonly kind: 'stashAndCarry' };

/** `PostCheckoutPullDialog.vue`'s own pending state (G-UX item 3) — everything the dialog needs
 *  to render "This branch is N commits behind `<upstream>` — pull now?" and, on confirm, for
 *  `resolvePostCheckoutPullDialog`'s caller to run the pull without a second lookup. */
export interface PostCheckoutPullPrompt {
  readonly branch: string;
  readonly remote: string;
  readonly upstreamShortName: string;
  readonly behind: number;
}

/** `RefRow.upstream` is `refs/remotes/<remote>/<name>` or `refs/heads/<name>` (a branch tracking a
 *  local branch). Only the first has a remote to pull from; `undefined` for the second is deliberate. */
export function remoteFromUpstreamRef(upstreamRef: string | undefined): string | undefined {
  if (upstreamRef === undefined) return undefined;
  const match = /^refs\/remotes\/([^/]+)\//.exec(upstreamRef);
  return match?.[1];
}

/**
 * One method per user-facing action, each: pre-flight, confirm (only on a hazard), run,
 * refresh/announce/surface. No component writes these out of order or calls `op.run` itself.
 *
 * Checkout's confirm step lives here: a hazard pre-flight sets `pendingCheckout`, a dialog watches
 * it, and `resolveCheckoutDialog` (Cancel passes `null`) settles the promise `runCheckout` awaits.
 * Other actions have no pre-flight; their input dialog is the confirm step.
 *
 * Gate: `canRun(opKind)` is `core`'s `canRunOp` over `statusSummary.inProgress`, never a `v-if`
 * chain. Busy flag: one op in flight; every method no-ops while `busy`, on top of driver serialization.
 */
export class OpsState {
  readonly busy: ShallowRef<boolean> = shallowRef(false);
  readonly statusSummary: ShallowRef<StatusSummary | undefined> = shallowRef(undefined);
  /** Why background auto-fetch stopped; `null` while it runs. Fed by `status.get` and `autoFetch.changed`. */
  readonly autoFetch: ShallowRef<AutoFetchStatus | null> = shallowRef(null);
  /** The latest failure, for the visible banner (`FailureBanner.vue`); the live region keeps
   *  announcing through `announcement` unchanged. Cleared when a later op settles OK. */
  readonly lastFailure: ShallowRef<FailureNotice | undefined> = shallowRef(undefined);
  /** Set after every action; `App.vue` forwards it to the live region. */
  readonly announcement: Ref<string> = createAnnouncementRef();

  // Each slot backs one confirm dialog; `pendingX` stays the public ref a dialog watches (`#xSlot.pending`).
  readonly #checkoutSlot = createPendingSlot<CheckoutPreflight, CheckoutRoute | null>();
  readonly pendingCheckout = this.#checkoutSlot.pending;

  // Remote ops are a sibling of the steps above, not folded into `#runSimple`: cancellation and
  // progress differ, and merging would make the local path pay for them. `#applyRemoteResult` is the other half.

  /** Which `RemoteOpKind` is currently running against this repo, or `undefined` — the toolbar's
   *  progress affordance and its cancel button both key off this, not `busy` (which is also true
   *  for local ops the toolbar renders no progress bar for). */
  readonly activeRemoteOp: ShallowRef<RemoteOpKind | undefined> = shallowRef(undefined);
  /** Latest throttled `remote.progress` for the op named by `activeRemoteOp` — `undefined` before
   *  the first chunk arrives (a trivially small fetch/push may emit none at all; the toolbar must
   *  not read that as a stall, matching probe 6). Cleared when the op finishes. */
  readonly remoteProgress: ShallowRef<RemoteProgress | undefined> = shallowRef(undefined);
  readonly #forcePushSlot = createPendingSlot<PendingForcePush, ForcePushRoute | null>();
  readonly pendingForcePush = this.#forcePushSlot.pending;
  /** Set the moment a strategy is known (preflight response, or an explicit override) and left
   *  in place after the pull finishes — see `PullStrategyInfo`'s own doc comment. */
  readonly pullStrategy: ShallowRef<PullStrategyInfo | undefined> = shallowRef(undefined);
  /** `runPull` confirm step for `dirtyNonFastForward`. `PullPreflight.routes` offers only
   *  `"stashAndCarry"`, so `resolvePullDialog`'s boolean says whether to take it. */
  readonly pendingPull: ShallowRef<PullPreflight | undefined> = shallowRef(undefined);
  /** G-UX (item 3): `PostCheckoutPullDialog.vue`'s own pending state — "when checking out a
   *  branch that advanced, ask if I want to pull it too". Set only after `runCheckout` itself has
   *  finished (its `busy` hold released) — see `#maybePromptPostCheckoutPull`'s own doc comment. */
  readonly pendingPostCheckoutPull: ShallowRef<PostCheckoutPullPrompt | undefined> =
    shallowRef(undefined);

  readonly #bridge: BridgeClient;
  readonly #refs: RefsState;
  /** `kiraSpace.checkout.autoStash` read point. Required: omitting it would pin the schema default and ignore the user's opt-out. */
  readonly #repoSettings: RepoSettingsState;
  readonly #repo: RepoScopedReload;
  #resolvePull: ((proceed: boolean) => void) | undefined;
  #resolvePostCheckoutPull: ((proceed: boolean) => void) | undefined;
  readonly #unsubscribeProgress: () => void;
  readonly #unsubscribeAutoFetch: () => void;
  /** The server runs one goroutine per request, so two `refreshStatus` calls in quick succession
   *  (two `repo.changed` events back to back) can reply out of order. */
  readonly #statusRequest = createLatestRequest<StatusSummary>(isCancelledTransport);

  constructor(bridge: BridgeClient, refs: RefsState, repoSettings: RepoSettingsState) {
    this.#bridge = bridge;
    this.#refs = refs;
    this.#repoSettings = repoSettings;
    // Any change at all (a ref write OR a worktree/index touch) can move `inProgress`,
    // `dirtyPaths` or the upstream ahead/behind counts — unlike `RefsState`, which only cares
    // about `refsChanged`, this refreshes on both event kinds (no `kind` filter below).
    this.#repo = new RepoScopedReload(bridge, 'gitOps', {
      onChanged: () => {
        this.#repo.fireAndForget(() => this.refreshStatus());
      },
    });
    this.#unsubscribeProgress = bridge.on('remote.progress', (event) => {
      // Bound replies and events travel apart, so an event can land after the reply.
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
    // Confirm-dialog methods hold `busy` while awaiting a slot's `ask()`. Abandon it on repo switch, or
    // the old repo's dialog stays over the new repo with `busy` stuck. `#repo.repoId` is already the new
    // id, so each post-`ask()` guard returns and its `finally` clears `busy` like a cancel.
    this.#abandonPending();
    this.autoFetch.value = null;
    this.lastFailure.value = undefined;
    if (repoId === undefined) {
      this.statusSummary.value = undefined;
      return;
    }
    this.#repo.fireAndForget(() => this.refreshStatus());
  }

  /** Settles every pending confirm dialog and pull prompt with its cancel value; used by `setRepoId` and `dispose`. */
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

  /** Announces only the running -> stopped transition, never a status refresh that repeats it. */
  #setAutoFetch(next: AutoFetchStatus | null): void {
    const was = this.autoFetch.value;
    this.autoFetch.value = next;
    if (next !== null && was === null) {
      this.announcement.value = composeAutoFetchStoppedAnnouncement(next.kind);
    }
  }

  /** "Review branch changes" from either ref menu. A read, not an op: no pre-flight, hazard,
   *  `canRunOp` gate or `op.run`, so it skips `#runSimple`. `review.open` resolves host-side. */
  async openReview(branch: string): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    await this.#bridge.request('review.open', { repoId, branch });
  }

  // -------------------------------------------------------------------------------------
  // checkout
  // -------------------------------------------------------------------------------------

  /** Routing table, checked in order:
   *
   *  1. `inProgressOperation` among `blockers`: fall through to the dialog; the server offers no new route for it.
   *  2. `routes` has both `'detachHere'` and `'autoStash'`: re-issue `{ mode: 'detach', autoStash: true }`,
   *     clearing a worktree conflict and a dirty tree together.
   *  3. `'detachHere'` only: `{ mode: 'detach', autoStash: false }`.
   *  4. `'autoStash'` only and the `kiraSpace.checkout.autoStash` setting is on:
   *     `{ mode: <requested mode>, autoStash: true }`.
   *  5. Otherwise: the dialog (discard / stashAndCarry / cancel).
   */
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

  /** Path count a pre-flight reported: the set an auto-stash's whole-tree `stash push` sweeps, so it
   *  matches `composeAutoStashAnnouncement`. Computed once here. */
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
    // Capture before any write so the post-checkout pull prompt sees ahead/behind as before the switch;
    // `track` is stale until the `repo.changed` reload lands.
    const targetTrack = this.#refs.branches.value.find((b) => b.shortName === target)?.track;
    // Set at each point below where a switch-mode checkout actually lands on `target` as a branch
    // (never a detach, never a route this method cannot cleanly resolve `result.ok` for — see
    // `#maybePromptPostCheckoutPull`'s own doc comment on why `stashAndCarry` is out of scope).
    let landedOnBranch = false;
    try {
      const preflight = await this.#bridge.request('preflight.checkout', { repoId, target, mode });
      const auto = this.#resolveAutoCheckoutRoute(preflight, mode);
      if (auto !== null) {
        // Origin branch, read before the write; tags the auto-stash entry.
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
        // The active repo can change while the dialog is open (e.g. "Open in graph" calls `repo.open`).
        // The write would hit the right repo but `#applyResult` would apply to the wrong one, so abandon the route.
        if (this.#repo.repoId !== repoId) return;
        if (route === null) {
          this.announcement.value = t('git.op.cancelled.checkout.announce');
          return;
        }
        if (route.kind === 'stashAndCarry') {
          // `stashAndCarry`: `discardLocalChanges: false` since the stash push clears the tree. Inline,
          // not a public method, so it shares this call's `busy` hold. Never auto-stashes.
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

  /** Offer to pull after checking out a branch that advanced. Runs after `runCheckout` releases `busy`,
   *  since `runPull` is gated on `!busy`. `targetTrack` is the pre-switch snapshot; `'gone'`, `undefined`
   *  or `behind <= 0` mean nothing to ask. The remote comes from the branch's `upstream` ref, not
   *  `defaultRemote`, so a multi-remote repo pulls from the right one. Does not cover the
   *  `stashAndCarry` route: `#stashAndCarry` reports its own success with no `result.ok` to key off. */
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
    // No repoId re-check needed: `runPull` re-validates identity with its own `this.#repo.repoId`
    // capture, and pulls (or no-ops) against whatever repo is active.
    if (!proceed) return;
    await this.runPull(remote, target);
  }

  #confirmPostCheckoutPull(prompt: PostCheckoutPullPrompt): Promise<boolean> {
    this.pendingPostCheckoutPull.value = prompt;
    return new Promise((resolve) => {
      this.#resolvePostCheckoutPull = resolve;
    });
  }

  /** The prompt's own Pull now/Not now buttons call this — `false` for Not now, matching every
   *  other confirm dialog's own `false`/`null`-for-decline convention as closely as a boolean
   *  route can. */
  resolvePostCheckoutPullDialog(proceed: boolean): void {
    this.pendingPostCheckoutPull.value = undefined;
    const resolve = this.#resolvePostCheckoutPull;
    this.#resolvePostCheckoutPull = undefined;
    resolve?.(proceed);
  }

  /** `CheckoutDialog.vue`'s own Discard/Cancel buttons call this — `null` for Cancel, matching
   *  the other dialogs' convention. */
  resolveCheckoutDialog(route: CheckoutRoute | null): void {
    this.#checkoutSlot.resolve(route);
  }

  // stash

  /** The create dialog is the confirm step. Git's `No local changes to save` exits 0 with no error,
   *  so only a before/after stash-count comparison tells "stashed" from "nothing to stash". */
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

  /** `apply` — the stash survives regardless of outcome (it accepts a raw sha, so this
   *  needs no `stash@{index}` addressing or position re-verification at all). `restoreIndex` defaults to true (`--index`: staged state comes back as stashed), a
   *  plain caller preference (`StashList.vue`'s own row-menu choice). */
  async runStashApply(entry: StashEntry, restoreIndex = true): Promise<OpResult | undefined> {
    return this.#runStashPopLike('apply', entry, restoreIndex);
  }

  /** `pop` — REFUSES a raw sha (probe 8), so the executed op addresses `stash@{index}`; the
   *  service re-verifies that position immediately before writing and the write removes the
   *  entry on success. */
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

  /** No pre-flight endpoint exists for `stashDrop` (`git stash drop` cannot fail in a way worth
   *  predicting), so — like `tagDelete`/`branchDelete` — this runs directly with no confirm
   *  dialog; the announcement below stands in as the "confirmation". */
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

  /** `StashDialog.vue`'s branch mode — the live preflight it re-renders as the user types a name,
   *  a read-only round trip. Not gated by `busy`: a
   *  read, like `previewPullStrategy`, not an operation. */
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

  /** `stash branch` gets no pop prediction (probe 11: clean by construction) but IS non-atomic on
   *  a mid-way failure (OQ6) — `StashDialog.vue`'s own branch mode has already run the classifier
   *  via `previewStashBranch` and is the confirm step, so this runs directly like `branchCreate`. */
  async runStashBranch(entry: StashEntry, name: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'stashBranch', branch: name, sha: entry.sha, index: entry.index },
      (ok) =>
        ok ? t('git.op.stashBranch.announce', { name, label: stashLabel(entry) }) : undefined,
      'stashBranch',
    );
  }

  // Worktree support: `#runSimple` one-liners; the dialog already collected/confirmed input.
  // -------------------------------------------------------------------------------------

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

  /** `confirmToken` is present only for the dirty route, read from a fresh `preflight.worktreeRemove`.
   *  `force` derives from whether a token was supplied; the server re-derives it from its own
   *  preflight, so a stale claim is refused, never accepted. */
  async runWorktreeRemove(path: string, confirmToken?: string): Promise<OpResult> {
    return this.#runSimple(
      { kind: 'worktreeRemove', path, force: confirmToken !== undefined, confirmToken },
      (ok) => (ok ? t('git.op.removeWorktree.announce', { path }) : undefined),
      'removeWorktree',
    );
  }

  /**
   * The `stashAndCarry` route, shared by `runCheckout` and `runPull` (each confirms first); they differ
   * only in `runMiddle` and success wording.
   *
   * Push, run, then pop. The middle op always runs once the push succeeds. A conflicting pop keeps
   * the stash and leaves the conflict in the tree; the failure is announced.
   *
   * `repoId` is the caller's captured id, not a fresh read: if the active repo changed during the
   * confirm dialog, the sequence would disagree with the identity `runMiddle` was built against.
   * Re-checked after each await: via `#applyResult`'s guard for push/pop, explicitly for `runMiddle`,
   * which writes `#refs`/`statusSummary` directly.
   */
  async #stashAndCarry(
    repoId: string,
    runMiddle: () => Promise<CarryMiddleResult>,
    action: OpAction,
    announceMiddleOk: () => string,
  ): Promise<void> {
    // A post-push stash list is not proof `stashPush` created anything: an untracked-only tree makes
    // `git stash push` (no `-u`) print "No local changes to save" and exit 0. With a pre-existing stash,
    // `entries[0]` would then be an unrelated entry that stashPop would apply and delete. Compare
    // entry counts before/after, as `runStashPush` does.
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
    // Same identity guard as #applyResult's own (this write isn't routed through it, since
    // CarryMiddleResult isn't an OpResult) — a repo switch during runMiddle must not land its
    // head/inProgress on whatever repo is displayed now.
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
      // `stashPush` was a no-op (clean tree, or untracked-only without `-u`; `top` is an unrelated
      // entry), so there is nothing to carry back or pop.
      this.announcement.value = announceMiddleOk();
      return;
    }

    const popWith = (restoreIndex: boolean) =>
      this.#bridge.request('op.run', {
        repoId,
        op: { kind: 'stashPop', sha: top.sha, index: top.index, restoreIndex },
      });
    let popResult = await popWith(true);
    // The middle step moved HEAD, so staged changes may no longer apply as staged. The refused
    // pop leaves the stash in place, so retry once without the index and say so.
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

  // Branch/tag mutations and in-progress op controls: no pre-flight; the input dialog is the confirm step.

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

  // remote ops

  /** `PullStrategyPicker.vue` read: what the ladder resolves to now with no override. A read, not an op. */
  async previewPullStrategy(branch: string): Promise<PullPreflight | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return undefined;
    return this.#bridge.request('remote.pullPreflight', { repoId, branch });
  }

  /** `--prune` on, `--prune-tags` off (an unpushed tag is user work). Not exposed as a toolbar option. */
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

  /**
   * `remote.pullPreflight` always runs first and `pullStrategy` is set from it before `remote.run`, so
   * the toolbar shows exactly what will run. `explicitStrategy` overrides the strategy (user choice wins,
   * `source: "explicit"`) but not the dirty-tree check: `blockers` is evaluated against the default-resolved
   * strategy, since the preflight cannot ask "blocked under strategy X". Imprecise only when an override
   * changes whether history would be rewritten.
   *
   * A `dirtyNonFastForward` blocker opens `pendingPull`: cancel ends the pull; confirm stashes, pulls,
   * and pops, as in `runCheckout` (`#stashAndCarry`).
   *
   * `rebaseMerges` comes from `preflight.rebaseMerges`; an explicit override always sends `false`,
   * never derived from `strategy === 'rebase'` or `source`.
   */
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
    // An explicit pick is a plain strategy choice; only the config ladder carries git's own "merges".
    const rebaseMerges = explicitStrategy === undefined ? preflight.rebaseMerges : false;

    if (preflight.blockers.length > 0) {
      const proceed = await this.#confirmPull(preflight);
      // Active repo can change while the dialog is open; same guard as `runCheckout`.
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

  /** `PullDialog.vue`'s own Stash-and-pull/Cancel buttons call this — `false` for Cancel. */
  resolvePullDialog(proceed: boolean): void {
    this.pendingPull.value = undefined;
    const resolve = this.#resolvePull;
    this.#resolvePull = undefined;
    resolve?.(proceed);
  }

  /** Plain push is never gated: no confirm, only the upstream question the preflight answers (`--set-upstream` is offered, not silent). */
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

  /**
   * `ForcePushDialog.vue` entry: a preflight (so the dialog shows the remote tip it would overwrite and
   * any matched protected pattern), then the dialog's confirm/cancel promise. `expectedRemoteTip` is
   * compared host-side just before spawning, so a change fails with `LeaseViolation` instead of
   * overwriting more than shown.
   */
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
    // Active repo can change while the dialog is open; same guard as `runCheckout`.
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

  /** `ForcePushDialog.vue`'s Cancel/confirm buttons call this — `null` for Cancel, matching
   *  `resolveCheckoutDialog`'s own convention. */
  resolveForcePushDialog(route: ForcePushRoute | null): void {
    this.#forcePushSlot.resolve(route);
  }

  /** `remote.cancel`: `false` (never an error) when nothing was cancellable, including a push or pull
   *  already past its fetch phase. Does not throw or touch `busy`/`activeRemoteOp`; `#runRemote`
   *  unwinds those when `remote.run` settles. */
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

  /** The remote-op half of `#applyResult`: reconciles `head`/`inProgress` exactly the same way
   *  (so a conflicting pull lands in the existing in-progress banner, unchanged), but — unlike
   *  `#applyResult` — never touches the op's own result shape. */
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

  /** A rejected request (reconnect race, socket drop, `E_GIT_UNAVAILABLE`) never reaches an
   *  `OpResult`, so no failure path above announces it, and every caller treats these methods as
   *  fire-and-forget. Announce instead of rethrowing; a local cancel stays silent. */
  #announceRejection(action: OpAction, error: unknown, stashed = false): void {
    if (error instanceof TransportError && error.code === 'cancelled') return;
    const message = errorText(error);
    this.#fail(action, { kind: 'Unknown', message }, false, stashed);
  }

  /** Every failure the user should see: the live-region text (unchanged wording) plus the visible
   *  banner notice. `logged` says whether the Operations log recorded it. A user cancel announces
   *  but never raises the banner. */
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

  /** The banner half of `#fail`, for outcomes whose announcement text is composed elsewhere. */
  #noteFailure(action: OpAction, error: OpFailureError | undefined, logged: boolean): void {
    if (error?.kind === 'Cancelled') return;
    this.lastFailure.value = composeFailureNotice(action, error, logged);
  }

  /** The `OpResult` a caller that reads `.ok` sees when no request completed. Never applied to
   *  state (`#applyResult` is not called with it); `head`/`inProgress` echo what is displayed. */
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

  /** Step 4's synchronous half: applies `head`/`inProgress` before the `repo.changed` event triggers
   *  the fuller reconcile.
   *
   *  `repoId` is the calling op's captured id: the active repo can change during an await or dialog
   *  (`repo.open` from "Open in graph"), and applying a stale result would corrupt the displayed
   *  repo. `refreshStatus`/`#runRemote` apply the same check. */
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
