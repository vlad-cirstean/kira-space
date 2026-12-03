import type { CompiledQuery, LoadedScanResult, SearchField, SearchScope } from '@kira/git-core';
import { compileQuery, matchRef, searchLoadedCommits } from '@kira/git-core';
import type { GitHostInfo, RefRow, ResultOf } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import { type ComputedRef, computed, type ShallowRef, shallowRef, watch } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { createCancellableTimer } from './cancellableTimer.ts';
import type { ChangeRequestState } from './changeRequests.ts';
import type { GraphViewState } from './graphView.ts';
import type { RefsState } from './refs.ts';

export type SearchRunResult = ResultOf<'search.run'>;

/** Client-side time box for `searchLoadedCommits`: bounds how long one synchronous scan holds the main
 *  thread. Unrelated to `TIMING.search`, which bounds how often a process spawns. */
const LOADED_SCAN_BUDGET_MS = 120;
/** OQ3: loaded-hit cap. A scan that hit it is `truncated`, so `matchCount` reports inexact — this
 *  bounds how many rows `SearchResults.vue` could ever render from the client-side half. */
const LOADED_HIT_LIMIT = 500;
/** `#runLoadedScan` re-scans the whole loaded store from row 0 (no incremental mode). Wiring it to every
 *  `loadedRows` change let the `revealSha` page-by-page loop fire dozens of full scans in a burst. This
 *  window coalesces a `loadMore()` burst into one scan at the final row count, yet stays imperceptible
 *  for a single page. A real query/scope change is not debounced: typing must re-scan synchronously. */
const LOADED_SCAN_COALESCE_MS = 50;
/** Below this, a query matches most of a repository and a ~1 s tail walk on the first keystroke is the
 *  wrong trade. Exported so `SearchResults.vue` can tell a too-short query from `tailSkippedByExhaustion`. */
export const MIN_TAIL_QUERY_LENGTH = 2;
/** Once the whole history is loaded and this small, the tail scan adds only body-only matches, not worth
 *  a ~1 s walk per keystroke. `runBodySearch()` is the on-demand override. */
const SKIP_TAIL_MAX_ROWS = 20_000;

/** A ref hit for `SearchResults.vue`'s grouped listbox, showing its kind so a same-named tag and branch
 *  differ. Carries the whole `RefRow`: selecting needs `peeledObjectId ?? objectId`. */
export interface RefHit {
  readonly ref: RefRow;
  readonly fields: readonly SearchField[];
}

/** A commit hit merged across the loaded and tail halves. `row` is `-1` for a tail-only hit not yet
 *  paged into `GraphViewState.store`; `revealSha` turns it into a real row. */
export interface CommitHit {
  readonly sha: string;
  readonly row: number;
  readonly subject: string;
  readonly authorName: string;
  readonly authorEmail: string;
  readonly authorTime: number;
  readonly fields: readonly SearchField[];
}

const EMPTY_HITS: readonly never[] = Object.freeze([]);

function toRefHit(ref: RefRow, fields: readonly SearchField[]): RefHit {
  return { ref, fields };
}

/**
 * Merges the halves: loaded hits first (in walk order; the store is the walk), each carrying every field
 * either half found for its sha (a body-only match on a loaded row folds into that row's entry), then
 * tail hits whose sha is not yet loaded, in tail order, which sorts after every loaded hit.
 * `overlapCount` is what `matchCount` subtracts: tail hits that were already in `loaded.hits`, not merely
 * paged into the store. A body-only match on a loaded row is loaded but never a loaded hit (the client
 * scan never reads `body`); counting it as overlap zeroed it out of `matchCount.n`.
 * Exported for `buildCommitHits.spec.ts`: the merge is subtle enough to need pure-function coverage.
 */
export function buildCommitHits(
  rowOfSha: (sha: string) => number,
  shaAt: (row: number) => string,
  subjectAt: (row: number) => string,
  authorAt: (row: number) => {
    readonly name: string;
    readonly email: string;
    readonly timestamp: number;
  },
  loaded: LoadedScanResult | undefined,
  tail: SearchRunResult | undefined,
): { readonly hits: readonly CommitHit[]; readonly overlapCount: number } {
  const byRow = new Map<number, Set<SearchField>>();
  for (const hit of loaded?.hits ?? []) byRow.set(hit.row, new Set(hit.fields));

  let overlapCount = 0;
  const tailOnly: CommitHit[] = [];
  if (tail?.kind === 'ok') {
    for (const hit of tail.hits) {
      const row = rowOfSha(hit.sha);
      if (row >= 0) {
        // `overlapCount` counts only hits already in `loaded.hits` (row was in `byRow` before this loop),
        // not rows merely paged in: a body-only match on a loaded row was never a loaded hit, and counting
        // it as overlap dropped it from `matchCount.n` (0 loaded + 1 tail - 1 overlap = 0) despite its `CommitHit`.
        const existing = byRow.get(row);
        if (existing) {
          overlapCount++;
          for (const f of hit.fields) existing.add(f);
        } else {
          byRow.set(row, new Set(hit.fields));
        }
      } else {
        tailOnly.push({
          sha: hit.sha,
          row: -1,
          subject: hit.subject,
          authorName: hit.authorName,
          authorEmail: hit.authorEmail,
          authorTime: hit.authorTime,
          fields: hit.fields,
        });
      }
    }
  }

  const loadedEntries = [...byRow.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([row, fields]): CommitHit => {
      const author = authorAt(row);
      return {
        sha: shaAt(row),
        row,
        subject: subjectAt(row),
        authorName: author.name,
        authorEmail: author.email,
        authorTime: author.timestamp,
        fields: [...fields],
      };
    });

  return { hits: [...loadedEntries, ...tailOnly], overlapCount };
}

/**
 * The search box as reactive state, shaped like `RefsState`/`StashState` so `SearchBox.vue` and
 * `SearchResults.vue` consume it directly. Three toggles and a scope compile into one query matched by
 * two halves: `refHits`/`loaded` are synchronous folds (`matchRef`/`searchLoadedCommits`, 13-38 ms) run
 * per keystroke; `tail` is a debounced `search.run` covering what the loaded store cannot (commit bodies).
 *
 * Does not highlight (driven off `searchGeneration`), open a dropdown, own focus, or call
 * `GraphViewState.revealSha`: `next()`/`previous()` only move `activeIndex` over `commitHits`, and
 * `App.vue` watches `activeHit` to reveal and select.
 */
export class SearchState {
  readonly text: ShallowRef<string> = shallowRef('');
  readonly caseSensitive: ShallowRef<boolean> = shallowRef(false);
  readonly wholeWord: ShallowRef<boolean> = shallowRef(false);
  readonly regex: ShallowRef<boolean> = shallowRef(false);
  readonly scope: ShallowRef<SearchScope> = shallowRef('both');

  /** Recompiled per keystroke, never throws (probe 4) — see `core`'s `compileQuery`. */
  readonly compiled: ComputedRef<CompiledQuery>;
  /** The repo's code host, naming change-request fields in result labels. */
  readonly host: ComputedRef<GitHostInfo | null>;
  /** `compiled.kind === "invalid"`'s own message, or `undefined` — `SearchBox.vue`'s inline error,
   *  wired to the input via `aria-describedby`. */
  readonly error: ComputedRef<string | undefined>;
  /** Pure — computed straight off `RefsState`, no RPC (OQ4). Empty whenever `scope` is
   *  `"commits"` or the query does not compile to `"ok"`. */
  readonly refHits: ComputedRef<readonly RefHit[]>;
  /** `searchLoadedCommits`'s own last result — `undefined` before the first compile, or whenever
   *  `scope` is `"refs"` (nothing to scan for). */
  readonly loaded: ShallowRef<LoadedScanResult | undefined> = shallowRef(undefined);
  /** `search.run`'s own last reply — `undefined` before the first request settles, whenever the
   *  tail was skipped (OQ1) or never scheduled (query too short, or `scope` is `"refs"`). */
  readonly tail: ShallowRef<SearchRunResult | undefined> = shallowRef(undefined);
  /** True once a `refsChanged` landed since `tail` was populated. The tail is never silently re-run
   *  (search is a question asked at a moment), so `SearchResults.vue` shows a stale hint. Cleared by
   *  the next successful tail request or `setRepoId`. */
  readonly tailStale: ShallowRef<boolean> = shallowRef(false);
  /** Message of the last `search.run` rejection (not a local cancel); `undefined` otherwise. The
   *  unloaded history was never searched then, so `matchCount` is inexact and the results show a
   *  notice. Cleared when the next tail run starts. */
  readonly tailError: ShallowRef<string | undefined> = shallowRef(undefined);
  readonly commitHits: ComputedRef<readonly CommitHit[]>;
  readonly matchCount: ComputedRef<{ readonly n: number; readonly exact: boolean }>;
  readonly activeIndex: ShallowRef<number> = shallowRef(-1);
  readonly activeHit: ComputedRef<CommitHit | undefined>;
  readonly searching: ShallowRef<boolean> = shallowRef(false);
  /** Bumped when a keystroke settles into a new `loaded` result (including a clear); `CommitGrid.vue`
   *  watches it to re-render the message highlight. */
  readonly searchGeneration: ShallowRef<number> = shallowRef(0);
  /** Skip condition, exposed so `SearchResults.vue` can tell why the tail did not run. Only this reason
   *  merits the on-demand override; a too-short query or `scope: "refs"` do not (checked via `MIN_TAIL_QUERY_LENGTH`). */
  readonly tailSkippedByExhaustion: ComputedRef<boolean>;
  /** Total loaded row count for the "searched N of M loaded commits" footer; `LoadedScanResult` carries
   *  only how far the scan reached. Proxies `#graph.loadedRows`. */
  readonly loadedRowCount: ComputedRef<number>;

  readonly #bridge: BridgeClient;
  readonly #refs: RefsState;
  readonly #graph: GraphViewState;
  /** Optional so a caller with nothing to match PRs against leaves `matchRef`'s `pr` arg `undefined`. */
  readonly #changeRequests: ChangeRequestState | undefined;
  #repoId: string | undefined;
  #tailController: AbortController | undefined;
  readonly #tailTimer = createCancellableTimer(() => this.#runTail(), TIMING.search);
  readonly #loadedScanTimer = createCancellableTimer(
    () => this.#runLoadedScanNow(),
    LOADED_SCAN_COALESCE_MS,
  );
  readonly #unsubscribeRefsChanged: () => void;
  readonly #stopWatchers: readonly (() => void)[];

  constructor(
    bridge: BridgeClient,
    refs: RefsState,
    graph: GraphViewState,
    changeRequests?: ChangeRequestState,
  ) {
    this.#bridge = bridge;
    this.#refs = refs;
    this.#graph = graph;
    this.#changeRequests = changeRequests;
    this.host = computed(() => changeRequests?.host.value ?? null);

    this.compiled = computed(() =>
      compileQuery({
        text: this.text.value,
        caseSensitive: this.caseSensitive.value,
        wholeWord: this.wholeWord.value,
        regex: this.regex.value,
        scope: this.scope.value,
      }),
    );
    this.error = computed(() => {
      const compiled = this.compiled.value;
      return compiled.kind === 'invalid' ? compiled.message : undefined;
    });
    this.refHits = computed(() => {
      const compiled = this.compiled.value;
      if (compiled.kind !== 'ok' || this.scope.value === 'commits') return EMPTY_HITS;
      const ok = compiled;
      const hits: RefHit[] = [];
      const collect = (rows: readonly RefRow[]): void => {
        for (const row of rows) {
          const changeRequest = this.#changeRequests?.byBranch.value.get(row.shortName);
          const fields = matchRef(row, ok, changeRequest);
          if (fields.length > 0) hits.push(toRefHit(row, fields));
        }
      };
      // Order: local branches, remote-tracking branches, tags.
      collect(this.#refs.branches.value);
      collect(this.#refs.remoteBranches.value);
      collect(this.#refs.tags.value);
      return hits;
    });
    const commitHitsResult = computed(() =>
      buildCommitHits(
        (sha) => this.#graph.store.rowOfSha(sha),
        (row) => this.#graph.store.shaAt(row),
        (row) => this.#graph.store.subjectAt(row),
        (row) => this.#graph.store.authorAt(row),
        this.loaded.value,
        this.tail.value,
      ),
    );
    this.commitHits = computed(() => commitHitsResult.value.hits);
    this.matchCount = computed(() => {
      if (this.compiled.value.kind !== 'ok') return { n: 0, exact: true };
      const loaded = this.loaded.value;
      const tail = this.tail.value;
      const loadedLen = loaded?.hits.length ?? 0;
      const tailTotal = tail?.kind === 'ok' ? tail.total : 0;
      const n = loadedLen + tailTotal - commitHitsResult.value.overlapCount;
      // Exact only when both halves saw everything: the client scan never hit its time box and a tail
      // that ran scanned to git's end uncapped. A skipped tail stays exact (the store is the whole rev
      // set); a capped or time-boxed tail does not.
      const loadedExact = loaded === undefined || (loaded.complete && !loaded.truncated);
      // An `invalidPattern` tail is NOT exact — like a failed request, it is silent about the
      // whole not-yet-walked tail (and therefore any body-only match).
      const tailExact =
        this.tailError.value === undefined &&
        (tail === undefined || (tail.kind === 'ok' && !tail.truncated && tail.complete));
      return { n, exact: loadedExact && tailExact };
    });
    // Entering a scope that can show a ref hit may touch the network: warm `byBranch` so the next
    // keystroke's synchronous `refHits` already has PR records. Unlike `RefsPopover.vue`, uncapped:
    // a search can match any branch. `ensureSnapshot` bounds requests in flight and skips resolved or
    // in-flight branches. A repo with very many branches pays a one-time cost per scope entry.
    watch(this.scope, (scope) => {
      if (scope === 'commits' || this.#changeRequests === undefined) return;
      const names = [...this.#refs.branches.value, ...this.#refs.remoteBranches.value].map(
        (r) => r.shortName,
      );
      void this.#changeRequests.ensureSnapshot(names);
    });
    this.activeHit = computed(() => this.commitHits.value[this.activeIndex.value]);
    this.tailSkippedByExhaustion = computed(
      () => this.#graph.exhausted.value && this.#graph.store.rowCount <= SKIP_TAIL_MAX_ROWS,
    );
    this.loadedRowCount = computed(() => this.#graph.loadedRows.value);

    this.#unsubscribeRefsChanged = bridge.on('repo.changed', (event) => {
      if (this.#repoId !== event.repoId || event.kind !== 'refsChanged') return;
      if (this.tail.value !== undefined) this.tailStale.value = true;
    });

    // Per-keystroke synchronous half: a query change re-scans immediately, never coalesced. Triggers
    // are compiled + generation; `loadedRows` is split out below and scope is deliberately not a trigger.
    const stopLoadedQuery = watch(
      [this.compiled, this.#graph.generation],
      () => this.#runLoadedScanNow(),
      { immediate: true },
    );
    // `loadedRows` changes coalesce through `LOADED_SCAN_COALESCE_MS` instead of a from-row-0 scan per page.
    const stopLoadedRows = watch(this.#graph.loadedRows, () => this.#scheduleLoadedScan());
    // Debounced tail (hard part 6): a fresh timer per relevant change, so five keystrokes in
    // 300ms spawn at most one process, not five.
    const stopTail = watch(
      [this.text, this.scope, this.caseSensitive, this.wholeWord, this.regex],
      () => this.#scheduleTail(),
      { immediate: true },
    );
    this.#stopWatchers = [stopLoadedQuery, stopLoadedRows, stopTail];
  }

  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
    this.#tailTimer.stop();
    this.#tailController?.abort();
    this.tail.value = undefined;
    this.tailStale.value = false;
    this.tailError.value = undefined;
    this.searching.value = false;
    this.activeIndex.value = -1;
    // `loaded` is re-derived by the watcher above the moment `#graph`'s own state changes for the
    // new repo (a fresh `GraphViewState` always bumps `generation` on its next stream open) — no
    // explicit recompute is needed here.
  }

  /** `Enter`/`Shift+Enter`: commit matches only, never refs (a key that sometimes moves the grid and
   *  sometimes a dropdown cursor is a mode). Wraps; no-op with no hits. */
  next(): void {
    const len = this.commitHits.value.length;
    if (len === 0) return;
    this.activeIndex.value = (this.activeIndex.value + 1) % len;
  }

  previous(): void {
    const len = this.commitHits.value.length;
    if (len === 0) return;
    this.activeIndex.value = (this.activeIndex.value - 1 + len) % len;
  }

  /** "Search message bodies" override: forces one tail request though the small history is fully
   *  loaded, the one case the skip does not cover (a body-only match). No-op with no compiled query. */
  runBodySearch(): void {
    if (this.compiled.value.kind !== 'ok') return;
    this.#runTail();
  }

  /** `Esc`: clears the query and derived results. Toggles/scope stay: only the text is a question
   *  about now; the toggles are widget state, like `dateFormat`. */
  clear(): void {
    this.text.value = '';
  }

  #shouldRunTail(compiled: Extract<CompiledQuery, { kind: 'ok' }>): boolean {
    if (this.scope.value === 'refs') return false;
    if (this.text.value.length < MIN_TAIL_QUERY_LENGTH) return false;
    if (this.tailSkippedByExhaustion.value) return false;
    void compiled;
    return true;
  }

  /** Cancels any pending coalesced scan (see `LOADED_SCAN_COALESCE_MS`) and runs one immediately —
   *  the query/scope watcher's own handler, and `#scheduleLoadedScan`'s own settled call. */
  #runLoadedScanNow(): void {
    this.#loadedScanTimer.stop();
    const compiled = this.compiled.value;
    if (compiled.kind !== 'ok' || this.scope.value === 'refs') {
      this.loaded.value = undefined;
    } else {
      this.loaded.value = searchLoadedCommits(this.#graph.store, compiled, {
        limit: LOADED_HIT_LIMIT,
        budgetMs: LOADED_SCAN_BUDGET_MS,
      });
    }
    this.searchGeneration.value++;
  }

  /** Coalesces a burst of `loadedRows` changes into one `#runLoadedScanNow` after it settles. No-op
   *  with no compiled query, so no timer is armed for a scan that would do nothing. */
  #scheduleLoadedScan(): void {
    if (this.compiled.value.kind !== 'ok' || this.scope.value === 'refs') {
      this.#runLoadedScanNow();
      return;
    }
    this.#loadedScanTimer.start();
  }

  #scheduleTail(): void {
    this.#tailTimer.stop();
    const compiled = this.compiled.value;
    if (compiled.kind !== 'ok' || !this.#shouldRunTail(compiled)) {
      this.#tailController?.abort();
      this.tail.value = undefined;
      this.tailStale.value = false;
      this.tailError.value = undefined;
      return;
    }
    this.#tailTimer.start();
  }

  #runTail(): void {
    const repoId = this.#repoId;
    const compiled = this.compiled.value;
    if (repoId === undefined || compiled.kind !== 'ok') return;
    this.#tailController?.abort();
    const controller = new AbortController();
    this.#tailController = controller;
    const query = {
      text: this.text.value,
      caseSensitive: this.caseSensitive.value,
      wholeWord: this.wholeWord.value,
      regex: this.regex.value,
    };
    // "Still current" means "this settle is for the query that is still in the box" — matches
    // `StashState`/`DetailState`'s own convention of checking identity against the live ref
    // rather than trusting closure state once an await has crossed.
    const stillCurrent = (): boolean =>
      this.text.value === query.text &&
      this.caseSensitive.value === query.caseSensitive &&
      this.wholeWord.value === query.wholeWord &&
      this.regex.value === query.regex;
    this.searching.value = true;
    this.tailError.value = undefined;
    this.#bridge
      .request('search.run', { repoId, query }, controller.signal)
      .then((result) => {
        if (!stillCurrent()) return;
        this.tail.value = result;
        this.tailStale.value = false;
      })
      .catch((error: unknown) => {
        if (error instanceof TransportError && error.code === 'cancelled') return;
        if (!stillCurrent()) return;
        // `search.run` answers a bad pattern as data, so a rejection is a transport or git
        // failure. The loaded half still stands; the notice says the rest was not searched.
        this.tailError.value = errorText(error);
      })
      .finally(() => {
        if (this.#tailController === controller) {
          this.#tailController = undefined;
          this.searching.value = false;
        }
      });
  }

  dispose(): void {
    this.#unsubscribeRefsChanged();
    for (const stop of this.#stopWatchers) stop();
    this.#tailTimer.stop();
    this.#loadedScanTimer.stop();
    this.#tailController?.abort();
  }
}
