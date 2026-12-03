import type { CommitStore } from '@kira/git-core';
import type {
  ChangeRequestIndex,
  ChangeRequestLookup,
  ChangeRequestRecord,
  GitHostInfo,
  HostStatus,
} from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { TIMING } from '@workbench/behaviour/timing';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { createCancellableTimer } from './cancellableTimer.ts';

/** `ensureSnapshot` worker-pool cap. Small enough that hundreds of branches never open more than a
 *  handful of requests at once, large enough that a normal branch list warms in one or two batches. */
const CHANGE_REQUEST_ENSURE_SNAPSHOT_CONCURRENCY = 6;

/** Budget on `rebuildAncestry`'s breadth-first walk. Bounds cost to the loaded window: a long-lived
 *  `main` whose tip has a PR would otherwise walk all loaded history each rebuild. 50,000 rows is well
 *  past any real window (`graph.loadMore` page size is 5,000), so it fires only in pathological cases. */
const CHANGE_REQUEST_ANCESTRY_WALK_BUDGET = 50_000;

/** Repos whose last-known PR facts are kept for an instant restore on a tab/repo switch. */
const CHANGE_REQUEST_REPO_CACHE_CAP = 8;

function sameRecords(
  a: ReadonlyMap<string, ChangeRequestRecord>,
  b: ReadonlyMap<string, ChangeRequestRecord>,
): boolean {
  if (a.size !== b.size) return false;
  for (const [name, record] of a) {
    const other = b.get(name);
    if (other === undefined || JSON.stringify(record) !== JSON.stringify(other)) return false;
  }
  return true;
}

interface RepoFacts {
  readonly bySha: ReadonlyMap<string, readonly ChangeRequestRecord[]>;
  readonly byBranch: ReadonlyMap<string, ChangeRequestRecord>;
  readonly noBranchChangeRequest: ReadonlySet<string>;
  readonly indexComplete: boolean;
}

/**
 * Sole client-side owner of every change request fact this app renders: the graph indicator's
 * per-commit lookup, the branch-tip badges/search per-branch lookup, and the single `HostStatus` the
 * commit-detail failure line reads. The per-commit half uses `DetailState.select`'s abort-and-recheck
 * discipline; the per-branch half is plain request-then-cache, since a branch's PR record has no
 * supersede-on-reselect race.
 *
 * `ensureSnapshot` takes the branch names to warm: this class holds no `RefsState` (only `bridge`,
 * like `DetailState`), so it cannot know which branches exist.
 *
 * Cost: `branch.resolveChangeRequest` is free only for a branch the bulk snapshot lists with an open
 * PR. Others fall through to the server's per-branch `PullsForBranch` host call, so every caller
 * scopes `branchNames` to what needs it (e.g. `RefsPopover.vue`'s rendered/capped sections), not all branches.
 */
export class ChangeRequestState {
  /** Per-commit PR records, set only on a resolved `"ok"`; `columns.ts` reads it by sha. An absent sha
   *  means render nothing (unresolved, in-flight, `disabled` and `unavailable` all collapse to that). */
  readonly bySha: ShallowRef<ReadonlyMap<string, readonly ChangeRequestRecord[]>> = shallowRef(
    new Map(),
  );
  /** Per-branch PR record — `RefsPopover.vue`'s own `#123` badge and `matchRef`'s own `pr` arm
   *  (via `state/search.ts`) both read this by branch short name. Absent means "no known PR (yet,
   *  or at all)" — same "render nothing" rule as `bySha`. */
  readonly byBranch: ShallowRef<ReadonlyMap<string, ChangeRequestRecord>> = shallowRef(new Map());
  /** Commits reachable from a PR branch's tip within the loaded window, by sha. Derived from `byBranch`
   *  by `rebuildAncestry`, never fetched or written elsewhere. */
  readonly changeRequestByAncestry: ShallowRef<ReadonlyMap<string, ChangeRequestRecord>> =
    shallowRef(new Map());
  /** Bumped on every change to `bySha`/`byBranch` — `CommitGrid.vue`'s own `pr.generation`
   *  watcher (a third instance of the `graphView.generation`/`search.searchGeneration` pattern)
   *  re-renders the message column on this alone. */
  readonly generation: ShallowRef<number> = shallowRef(0);
  /** Most recent non-`"ok"` `HostStatus` from either lookup; the commit-detail failure line reads it.
   *  Never decides what the grid renders. */
  readonly status: ShallowRef<HostStatus | undefined> = shallowRef(undefined);
  /** Raw result of the most recently settled `commit.resolveChangeRequests` for the selected sha.
   *  `CommitMeta.vue` needs the full union (`disabled`: no row; `unavailable`: `status.reason`; `ok`
   *  empty: "No change request"; `ok` entries: one row each), which `bySha` cannot answer. `undefined`
   *  while nothing is selected or a request is in-flight/debounced. */
  readonly selected: ShallowRef<ChangeRequestLookup | undefined> = shallowRef(undefined);
  /** The host serving this repo (its wording for change requests); `null` with no remote on a
   *  known host or with the host turned off. Labels read it, never a provider name. */
  readonly host: ShallowRef<GitHostInfo | null> = shallowRef(null);

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  #sha: string | null = null;
  #selectSha: string | undefined;
  readonly #selectTimer = createCancellableTimer(() => {
    if (this.#selectSha !== undefined) void this.#requestCommit(this.#selectSha);
  }, TIMING.preview);
  #selectController: AbortController | undefined;
  readonly #branchRequests = new Set<string>();
  /** Branches whose `branch.resolveChangeRequest` returned `"ok"` with no PR. `byBranch` holds only real
   *  records, so without this the `ensureSnapshot` dedup never matched a PR-less branch and every
   *  popover open, search-scope change or stack reload re-requested it forever. Separate so
   *  `byBranch.value.get(name)` keeps meaning "the branch's PR, if any". */
  readonly #noBranchChangeRequest = new Set<string>();
  /** Set when either lookup first answers `"disabled"` for this repo (provider off, or no host remote).
   *  Later resolves answer `"disabled"` synchronously with no request until the repo changes or
   *  `refsChanged` clears it (a remote may have been added). Arrow-keying a disabled repo issues zero requests. */
  #disabledForRepo = false;
  /** The repo's last seen `kiraSpace.gitHost.provider`; a different value drops every fact.
   *  `undefined` until the repo's first settings event, when the value only revalidates. */
  #hostSetting: string | undefined;
  readonly #unsubscribe: () => void;
  readonly #unsubscribeSettings: () => void;
  #headIndex: ReadonlyMap<string, readonly ChangeRequestRecord[]> = new Map();
  #headIndexGeneration = -1;
  /** Last-known facts of repos switched away from, oldest first. */
  readonly #repoFacts = new Map<string, RepoFacts>();
  /** Bumped by every `#clear()`: `setRepoId` and the `refsChanged` handler (same repo, server caches
   *  dropped). `ensureSnapshot` workers and `resolveBranch` capture it with `repoId`, since `repoId`
   *  alone cannot stop this repo's own warm-up from applying answers through a same-repo clear. */
  #clearGeneration = 0;
  /** True once the server's persisted index holds every change request of the repo: a branch
   *  absent from `byBranch` then has none, so the per-branch lookups below are skipped. */
  #indexComplete = false;
  #indexInFlight = false;
  #indexQueued = false;

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    // Stale-while-revalidate: the server keeps its own PR cache across a refs change and
    // refreshes it in the background, so the facts shown stay put and the answers swap in when the
    // re-requests below settle.
    this.#unsubscribe = bridge.on('repo.changed', (event) => {
      if (this.#repoId !== event.repoId) return;
      if (event.kind === 'changeRequestsChanged') void this.#loadIndex();
      else if (event.kind === 'refsChanged') this.#revalidate();
    });
    this.#unsubscribeSettings = bridge.on('repoSettings.changed', (event) => {
      if (this.#repoId !== event.repoId) return;
      const provider = event.settings['kiraSpace.gitHost.provider'];
      const previous = this.#hostSetting;
      this.#hostSetting = provider;
      if (previous === provider) return;
      if (previous === undefined) {
        // First event since the repo opened: the prior value is unknown, so keep the restored facts
        // and refresh them in place instead of dropping them.
        this.#revalidate();
        return;
      }
      // Facts and the disabled memo belong to the previous host choice.
      const sha = this.#sha;
      this.#clear();
      this.#sha = sha;
      this.#revalidate();
    });
  }

  /** Called whenever the active repo changes — mirrors `RefsState`/`DetailState`'s own
   *  `setRepoId`: cancels any in-flight/debounced request, stashes the outgoing repo's facts and
   *  shows the incoming repo's last-known ones at once while a background revalidation runs. */
  setRepoId(repoId: string | undefined): void {
    const previous = this.#repoId;
    if (previous !== undefined) this.#stashFacts(previous);
    this.#repoId = repoId;
    this.#hostSetting = undefined;
    this.#clear();
    this.host.value = null;
    if (repoId !== undefined) {
      void this.#loadHost(repoId);
      void this.#loadIndex();
    }
    const facts = repoId === undefined ? undefined : this.#repoFacts.get(repoId);
    if (facts === undefined) return;
    this.bySha.value = facts.bySha;
    this.byBranch.value = facts.byBranch;
    this.#noBranchChangeRequest.clear();
    for (const name of facts.noBranchChangeRequest) this.#noBranchChangeRequest.add(name);
    this.#indexComplete = facts.indexComplete;
    this.generation.value++;
    if (!this.#indexComplete) void this.#revalidateBranches();
  }

  /** Tells the server the window gained or lost focus: a regain syncs now, a blur only slows the
   *  periodic cadence. Fail-open like every lookup here. */
  async syncFocus(focused: boolean): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    try {
      await this.#bridge.request('branch.syncChangeRequests', { repoId, focused });
    } catch {
      // Fail-open: the server's own cadence still syncs.
    }
  }

  /** Reads the persisted index in one request and applies it in one assignment. Reloads coalesce:
   *  one in flight, one queued behind it. */
  async #loadIndex(): Promise<void> {
    if (this.#indexInFlight) {
      this.#indexQueued = true;
      return;
    }
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    this.#indexInFlight = true;
    const generation = this.#clearGeneration;
    try {
      const index = await this.#bridge.request('branch.changeRequestIndex', { repoId });
      if (this.#repoId !== repoId || this.#clearGeneration !== generation) return;
      this.#applyIndex(index);
    } catch {
      // Fail-open: the per-branch lookups still answer.
    } finally {
      this.#indexInFlight = false;
      if (this.#indexQueued) {
        this.#indexQueued = false;
        void this.#loadIndex();
      }
    }
  }

  #applyIndex(index: ChangeRequestIndex): void {
    if (index.branches.length === 0 && !index.complete) return;
    const next = new Map<string, ChangeRequestRecord>();
    for (const branch of index.branches) {
      next.set(branch.name, branch.changeRequest);
    }
    // A partial index only adds; a complete one is authoritative and also removes.
    const merged = index.complete ? next : new Map([...this.byBranch.value, ...next]);
    const changed =
      index.complete !== this.#indexComplete || !sameRecords(this.byBranch.value, merged);
    this.#indexComplete = index.complete;
    if (index.complete) this.#noBranchChangeRequest.clear();
    if (!changed) return;
    this.byBranch.value = merged;
    this.generation.value++;
  }

  async #loadHost(repoId: string): Promise<void> {
    try {
      const { host } = await this.#bridge.request('gitHost.info', { repoId });
      if (this.#repoId === repoId) this.host.value = host;
    } catch {
      // Fail-open: labels fall back to their neutral wording until the next load.
    }
  }

  #stashFacts(repoId: string): void {
    this.#repoFacts.delete(repoId);
    this.#repoFacts.set(repoId, {
      bySha: this.bySha.value,
      byBranch: this.byBranch.value,
      noBranchChangeRequest: new Set(this.#noBranchChangeRequest),
      indexComplete: this.#indexComplete,
    });
    for (const oldest of this.#repoFacts.keys()) {
      if (this.#repoFacts.size <= CHANGE_REQUEST_REPO_CACHE_CAP) break;
      this.#repoFacts.delete(oldest);
    }
  }

  #cancelInFlight(): void {
    this.#clearGeneration++;
    this.#selectController?.abort();
    this.#selectTimer.stop();
    this.#branchRequests.clear();
  }

  #clear(): void {
    this.#cancelInFlight();
    this.#sha = null;
    this.#noBranchChangeRequest.clear();
    this.#disabledForRepo = false;
    this.#indexComplete = false;
    this.bySha.value = new Map();
    this.byBranch.value = new Map();
    this.changeRequestByAncestry.value = new Map();
    this.selected.value = undefined;
    this.status.value = undefined;
    this.generation.value++;
  }

  /** Same-repo refs change: keeps every fact on screen, re-asks for the selected commit and every
   *  branch with a PR, and applies each answer as it lands. PR-less branches drop to unknown
   *  without a request (each would cost a host call); the next render asks lazily. */
  #revalidate(): void {
    this.#cancelInFlight();
    this.#disabledForRepo = false;
    this.#noBranchChangeRequest.clear();
    if (this.#repoId !== undefined) void this.#loadHost(this.#repoId);
    const sha = this.#sha;
    if (sha !== null) void this.#requestCommit(sha);
    void this.#loadIndex();
    if (!this.#indexComplete) void this.#revalidateBranches();
  }

  async #revalidateBranches(): Promise<void> {
    const repoId = this.#repoId;
    const generation = this.#clearGeneration;
    const names = [...this.byBranch.value.keys()].filter((name) => !this.#branchRequests.has(name));
    let next = 0;
    const worker = async (): Promise<void> => {
      while (next < names.length) {
        if (this.#repoId !== repoId || this.#clearGeneration !== generation) return;
        if (this.#disabledForRepo) return;
        const name = names[next];
        next += 1;
        if (name !== undefined) await this.#fetchBranch(name, repoId, generation, true);
      }
    };
    const workerCount = Math.min(CHANGE_REQUEST_ENSURE_SNAPSHOT_CONCURRENCY, names.length);
    await Promise.all(Array.from({ length: workerCount }, worker));
  }

  /** Selection changed (mirrored from `SelectionState`, as `DetailState.select`). Starts the
   *  `TIMING.preview` debounce, aborting any in-flight request. `null` clears the result immediately. */
  select(sha: string | null): void {
    this.#selectController?.abort();
    this.#selectTimer.stop();
    this.#sha = sha;
    if (sha === null) {
      this.selected.value = undefined;
      return;
    }
    if (this.#disabledForRepo) {
      this.selected.value = { kind: 'disabled' };
      return;
    }
    this.selected.value = undefined;
    this.#selectSha = sha;
    this.#selectTimer.start();
  }

  async #requestCommit(sha: string): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    const controller = new AbortController();
    this.#selectController = controller;
    const stillCurrent = (): boolean => this.#repoId === repoId && this.#sha === sha;
    try {
      const result = await this.#bridge.request(
        'commit.resolveChangeRequests',
        { repoId, sha },
        controller.signal,
      );
      if (!stillCurrent()) return;
      this.#applyCommitResult(sha, result);
    } catch (error) {
      if (error instanceof TransportError && error.code === 'cancelled') return;
      // Fail-open: a transport failure (host-side classifications arrive as `"unavailable"`) leaves the
      // selection unresolved. Nothing renders or throws.
    } finally {
      if (this.#selectController === controller) this.#selectController = undefined;
    }
  }

  #applyCommitResult(sha: string, result: ChangeRequestLookup): void {
    this.selected.value = result;
    if (result.kind === 'ok') {
      const next = new Map(this.bySha.value);
      next.set(sha, result.changeRequests);
      this.bySha.value = next;
    } else if (result.kind === 'unavailable') {
      this.status.value = result.status;
    } else if (result.kind === 'disabled') {
      this.#markDisabled();
    }
    this.generation.value++;
  }

  #markDisabled(): void {
    this.#disabledForRepo = true;
    if (this.bySha.value.size > 0) this.bySha.value = new Map();
    if (this.byBranch.value.size > 0) this.byBranch.value = new Map();
    this.#noBranchChangeRequest.clear();
  }

  /** Warms `byBranch` for every name in `branchNames` not cached or in flight; safe to call on every
   *  popover open. A small worker pool bounds concurrent requests regardless of branch count; the
   *  server's bulk snapshot already bounds host cost. */
  async ensureSnapshot(branchNames: readonly string[]): Promise<void> {
    const repoId = this.#repoId;
    // Captured before the pool starts: a repo switch or same-repo `refsChanged` clear mid-warm-up must
    // stop each worker's next request, not only discard answers.
    const generation = this.#clearGeneration;
    if (this.#indexComplete) return;
    const toFetch = branchNames.filter(
      (name) =>
        !this.byBranch.value.has(name) &&
        !this.#noBranchChangeRequest.has(name) &&
        !this.#branchRequests.has(name),
    );
    let next = 0;
    const worker = async (): Promise<void> => {
      while (next < toFetch.length) {
        if (this.#repoId !== repoId || this.#clearGeneration !== generation) return;
        const name = toFetch[next];
        next += 1;
        if (name !== undefined) await this.resolveBranch(name);
      }
    };
    const workerCount = Math.min(CHANGE_REQUEST_ENSURE_SNAPSHOT_CONCURRENCY, toFetch.length);
    await Promise.all(Array.from({ length: workerCount }, worker));
  }

  /** Resolves one branch's PR record for the `#123` badge and the search Refs scope. No-op when cached
   *  or in flight, so render-adjacent callers need no dedup. */
  async resolveBranch(branch: string): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    if (this.#disabledForRepo || this.#indexComplete) return;
    if (
      this.byBranch.value.has(branch) ||
      this.#noBranchChangeRequest.has(branch) ||
      this.#branchRequests.has(branch)
    )
      return;
    // A same-repo `refsChanged` leaves `repoId` unchanged; only `generation` detects it.
    await this.#fetchBranch(branch, repoId, this.#clearGeneration, false);
  }

  async #fetchBranch(
    branch: string,
    repoId: string | undefined,
    generation: number,
    revalidating: boolean,
  ): Promise<void> {
    if (repoId === undefined) return;
    this.#branchRequests.add(branch);
    try {
      const result = await this.#bridge.request('branch.resolveChangeRequest', { repoId, branch });
      if (this.#repoId !== repoId || this.#clearGeneration !== generation) return;
      if (result.kind === 'ok') {
        const previous = this.byBranch.value.get(branch);
        const first = result.changeRequests[0];
        if (first !== undefined) {
          const next = new Map(this.byBranch.value);
          next.set(branch, first);
          this.byBranch.value = next;
          this.#noBranchChangeRequest.delete(branch);
        } else {
          if (previous !== undefined) {
            const next = new Map(this.byBranch.value);
            next.delete(branch);
            this.byBranch.value = next;
          }
          this.#noBranchChangeRequest.add(branch);
        }
        if (!revalidating || JSON.stringify(previous) !== JSON.stringify(first)) {
          this.generation.value++;
        }
      } else if (result.kind === 'unavailable') {
        this.status.value = result.status;
      } else if (result.kind === 'disabled') {
        this.#markDisabled();
        this.generation.value++;
      }
    } catch {
      // Fail-open, as in `#requestCommit`.
    } finally {
      // A clear mid-request may have let a newer call re-`add()` this branch under the current
      // generation; this stale call's delete must not remove it, or a duplicate fetch could start.
      if (this.#clearGeneration === generation) this.#branchRequests.delete(branch);
    }
  }

  /** Rebuilds `changeRequestByAncestry` from the PR records in `byBranch`: a bounded breadth-first walk
   *  over `store`'s packed parent array, once per rebuild rather than per row. `store` is an argument
   *  because this class holds only `bridge`. `CommitGrid.vue` calls it from its `pr.generation`/
   *  `graphView.generation` triggers before `invalidateRowHeights`, so a PR resolution and its
   *  ancestry land in one render pass.
   *
   *  Base cutoff: each seeded branch's `record.baseRef` is resolved to a loaded row via
   *  `store.rowOfBranchTip` (local decoration lookup, no RPC) and that row's ancestor set (also
   *  budget-bounded, computed once per unique `baseRef`) is excluded: never tagged or expanded past,
   *  like `<base>..<branch>`. An unresolvable `baseRef` (outside the window, or never fetched under
   *  that name) means no exclusion for that branch; `rowOfBranchTip` explains why no RPC fallback exists.
   *
   *  `budget` defaults to `CHANGE_REQUEST_ANCESTRY_WALK_BUDGET`; overridable only so `pr.spec.ts` can
   *  prove the cutoff without a 50,000-row fixture. */
  rebuildAncestry(store: CommitStore, budget = CHANGE_REQUEST_ANCESTRY_WALK_BUDGET): void {
    const next = new Map<string, ChangeRequestRecord>();
    // First-writer-wins queue: every branch tip seeds the walk at once, in `byBranch`'s own
    // iteration order, so a commit reachable from two PR branches keeps whichever branch's own
    // entry happened to iterate first — deterministic per rebuild, never re-decided mid-walk.
    const queue: number[] = [];
    const recordOfRow = new Map<number, ChangeRequestRecord>();
    for (const record of this.byBranch.value.values()) {
      const row = store.rowOfSha(record.headSha);
      if (row === -1) continue; // The tip is outside the loaded window — contributes nothing.
      if (recordOfRow.has(row)) continue;
      recordOfRow.set(row, record);
      queue.push(row);
    }

    // Rows reachable from a resolved `baseRef` tip are excluded from the walk. `budget` is shared
    // with the main walk: one bounded cost, not two stacked.
    const excludedRows = new Set<number>();
    const baseAncestorCache = new Map<string, ReadonlySet<number>>();
    const baseAncestorsOf = (baseRef: string): ReadonlySet<number> => {
      const cached = baseAncestorCache.get(baseRef);
      if (cached !== undefined) return cached;
      const visited = new Set<number>();
      const baseRow = store.rowOfBranchTip(baseRef);
      if (baseRow !== -1) {
        const baseQueue = [baseRow];
        visited.add(baseRow);
        let baseHead = 0;
        while (baseHead < baseQueue.length && budget > 0) {
          const row = baseQueue[baseHead];
          baseHead += 1;
          budget -= 1;
          if (row === undefined) continue;
          for (const parentRow of store.parentsOf(row)) {
            if (parentRow === -1 || visited.has(parentRow)) continue;
            visited.add(parentRow);
            baseQueue.push(parentRow);
          }
        }
      }
      baseAncestorCache.set(baseRef, visited);
      return visited;
    };
    for (const record of recordOfRow.values()) {
      for (const row of baseAncestorsOf(record.baseRef)) excludedRows.add(row);
    }

    const visited = new Set<number>(queue);
    let head = 0;
    while (head < queue.length && budget > 0) {
      const row = queue[head];
      head += 1;
      budget -= 1;
      if (row === undefined) continue;
      const record = recordOfRow.get(row);
      if (record === undefined) continue;
      if (excludedRows.has(row)) continue; // behind the PR's own base — not the PR's commit.
      next.set(store.shaAt(row), record);
      for (const parentRow of store.parentsOf(row)) {
        if (parentRow === -1 || visited.has(parentRow) || excludedRows.has(parentRow)) continue;
        visited.add(parentRow);
        recordOfRow.set(parentRow, record);
        queue.push(parentRow);
      }
    }
    this.changeRequestByAncestry.value = next;
  }

  /** Lookup order: `bySha` first (authoritative per-commit host answer), `changeRequestByAncestry`
   *  second (derived, must never override a real answer), else `undefined`, which consumers render as
   *  nothing. Same shape as `bySha`, so `CommitGrid.vue` calls it directly. */
  changeRequestForCommit(sha: string): readonly ChangeRequestRecord[] | undefined {
    const direct = this.bySha.value.get(sha);
    if (direct !== undefined) return direct;
    const derived = this.changeRequestByAncestry.value.get(sha);
    return derived === undefined ? undefined : [derived];
  }

  /** The graph badge's lookup: only PRs whose head is exactly `sha` — from `byBranch` and from
   *  `bySha` entries whose `headSha` matches. Never ancestry: a branch's non-tip commits get none. */
  changeRequestsHeadedAt(sha: string): readonly ChangeRequestRecord[] | undefined {
    if (this.#headIndexGeneration !== this.generation.value) {
      const index = new Map<string, ChangeRequestRecord[]>();
      const add = (record: ChangeRequestRecord): void => {
        const list = index.get(record.headSha);
        if (list === undefined) index.set(record.headSha, [record]);
        else if (!list.some((r) => r.number === record.number)) list.push(record);
      };
      for (const record of this.byBranch.value.values()) add(record);
      for (const records of this.bySha.value.values()) for (const record of records) add(record);
      this.#headIndex = index;
      this.#headIndexGeneration = this.generation.value;
    }
    return this.#headIndex.get(sha);
  }

  dispose(): void {
    this.#selectController?.abort();
    this.#selectTimer.stop();
    this.#unsubscribe();
    this.#unsubscribeSettings();
  }
}
