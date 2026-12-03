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

/** Client-side time box for `searchLoadedCommits`: bounds how long one synchronous scan holds
 * the main thread; unrelated to `TIMING.search`. */
const LOADED_SCAN_BUDGET_MS = 120;
/** Loaded-hit cap: a scan that hit it is `truncated`, so `matchCount` is inexact. */
const LOADED_HIT_LIMIT = 500;
/** `#runLoadedScan` rescans from row 0; this window coalesces a `loadMore()` burst into one
 * scan. A query or scope change is not debounced. */
const LOADED_SCAN_COALESCE_MS = 50;
/** Below this a query matches most of a repository, so a ~1 s tail walk on the first keystroke
 * is the wrong trade. */
export const MIN_TAIL_QUERY_LENGTH = 2;
/** Once all history is loaded and this small, the tail adds only body-only matches: not worth a
 * ~1 s walk per keystroke. */
const SKIP_TAIL_MAX_ROWS = 20_000;

/** A ref hit for `SearchResults.vue`'s listbox, with its kind so a same-named tag and branch
 * differ; carries the whole `RefRow`. */
export interface RefHit {
  readonly ref: RefRow;
  readonly fields: readonly SearchField[];
}

/** A commit hit merged across the loaded and tail halves; `row` is `-1` for a tail-only hit not
 * yet paged into the store. */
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

/** Merges halves: loaded hits first (walk order), then unloaded tail hits. `overlapCount` is the
 * tail hits already in `loaded.hits`, which `matchCount` subtracts. */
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
        // Count overlap only for hits already in `loaded.hits`.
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

/** Search box state: toggles and scope compile into one query matched by `refHits`/`loaded`
 * (synchronous) and `tail` (debounced `search.run`). */
export class SearchState {
  readonly text: ShallowRef<string> = shallowRef('');
  readonly caseSensitive: ShallowRef<boolean> = shallowRef(false);
  readonly wholeWord: ShallowRef<boolean> = shallowRef(false);
  readonly regex: ShallowRef<boolean> = shallowRef(false);
  readonly scope: ShallowRef<SearchScope> = shallowRef('both');

  /** Recompiled per keystroke, never throws; see `core`'s `compileQuery`. */
  readonly compiled: ComputedRef<CompiledQuery>;
  /** The repo's code host, naming change-request fields in result labels. */
  readonly host: ComputedRef<GitHostInfo | null>;
  /** `compiled.kind === "invalid"`'s message, or `undefined`: `SearchBox.vue`'s inline error,
   * wired via `aria-describedby`. */
  readonly error: ComputedRef<string | undefined>;
  /** Pure; empty when `scope` is `"commits"` or the query does not compile to `"ok"`. */
  readonly refHits: ComputedRef<readonly RefHit[]>;
  /** `searchLoadedCommits`'s last result; `undefined` before the first compile or when `scope`
   * is `"refs"`. */
  readonly loaded: ShallowRef<LoadedScanResult | undefined> = shallowRef(undefined);
  /** `search.run`'s last reply; `undefined` before the first request settles or when the tail
   * was skipped or never scheduled. */
  readonly tail: ShallowRef<SearchRunResult | undefined> = shallowRef(undefined);
  /** True once `refsChanged` landed since `tail` filled; the tail is never silently re-run, so
   * `SearchResults.vue` shows a stale hint. */
  readonly tailStale: ShallowRef<boolean> = shallowRef(false);
  /** Message of the last `search.run` rejection (not a cancel): unloaded history went
   * unsearched, so `matchCount` is inexact. */
  readonly tailError: ShallowRef<string | undefined> = shallowRef(undefined);
  readonly commitHits: ComputedRef<readonly CommitHit[]>;
  readonly matchCount: ComputedRef<{ readonly n: number; readonly exact: boolean }>;
  readonly activeIndex: ShallowRef<number> = shallowRef(-1);
  readonly activeHit: ComputedRef<CommitHit | undefined>;
  readonly searching: ShallowRef<boolean> = shallowRef(false);
  /** Bumped when a keystroke settles into a new `loaded` result; `CommitGrid.vue` watches it to
   * re-render the highlight. */
  readonly searchGeneration: ShallowRef<number> = shallowRef(0);
  /** Exposed so `SearchResults.vue` can tell why the tail did not run; only this reason merits
   * the override. */
  readonly tailSkippedByExhaustion: ComputedRef<boolean>;
  /** Total loaded row count for the "searched N of M loaded commits" footer; proxies
   * `#graph.loadedRows`. */
  readonly loadedRowCount: ComputedRef<number>;

  readonly #bridge: BridgeClient;
  readonly #refs: RefsState;
  readonly #graph: GraphViewState;
  /** Optional so a caller with nothing to match PRs against leaves `matchRef`'s `pr` arg
   * `undefined`. */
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
      // Exact only when the client scan never hit its time box and the tail (if run) scanned to
      // git's end uncapped.
      const loadedExact = loaded === undefined || (loaded.complete && !loaded.truncated);
      // An `invalidPattern` tail is not exact: like a failed request, it is silent about the whole
      // not-yet-walked tail.
      const tailExact =
        this.tailError.value === undefined &&
        (tail === undefined || (tail.kind === 'ok' && !tail.truncated && tail.complete));
      return { n, exact: loadedExact && tailExact };
    });
    // Entering a ref-hit scope may touch the network: warm `byBranch` so `refHits` has PR records;
    // `ensureSnapshot` bounds requests.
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

    // Per-keystroke synchronous half: a query change re-scans immediately; scope is deliberately
    // not a trigger.
    const stopLoadedQuery = watch(
      [this.compiled, this.#graph.generation],
      () => this.#runLoadedScanNow(),
      { immediate: true },
    );
    // `loadedRows` changes coalesce through `LOADED_SCAN_COALESCE_MS` instead of a from-row-0 scan
    // per page.
    const stopLoadedRows = watch(this.#graph.loadedRows, () => this.#scheduleLoadedScan());
    // Debounced tail: a fresh timer per relevant change, so five keystrokes in 300 ms spawn at most
    // one process.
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
  }

  /** `Enter`/`Shift+Enter`: commit matches only, never refs (a mode otherwise); wraps, no-op
   * with no hits. */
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

  /** "Search message bodies" override: forces one tail request though the history is fully
   * loaded, the one case the skip misses. */
  runBodySearch(): void {
    if (this.compiled.value.kind !== 'ok') return;
    this.#runTail();
  }

  /** `Esc` clears the query and results; toggles and scope stay, since only the text is a
   * question about now. */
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

  /** Cancels any pending coalesced scan and runs one immediately; the query/scope watcher's
   * handler, and the settled call of `#scheduleLoadedScan`. */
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

  /** Coalesces a burst of `loadedRows` changes into one scan; no-op with no compiled query. */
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
    // This settle is for the query still in the box: check identity against the live ref after an
    // await.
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
        // `search.run` answers a bad pattern as data, so a rejection is a transport or git failure;
        // the notice says the rest was not searched.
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
