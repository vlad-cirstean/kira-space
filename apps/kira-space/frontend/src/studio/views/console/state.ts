import type { Plan as QueryPlan } from '@bindings-internal/queryplan/models.js';
import {
  type ConnectionKind,
  EXPLAIN_SUPPORTED_KINDS,
  explainThresholdOf,
} from '@shared/domain/connection';
import { newUuid } from '@shared/ids';
import type { Page } from '@shared/protocol/page';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { useSettingsStore } from '../../../state/settings';
import type { ConsoleTabRecord } from '../../../state/tabDomain';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { data } from '../../bridge/data';
import { useConnectionsStore } from '../../state/connections';
import { useStaleDataStore } from '../../state/staleData';
import { useDocumentPageStatsStore } from '../shared/document/pageStatsStore';
import { useDocumentRowsStore } from '../shared/document/rows';
import { applyLoadFailure, classifyLoadError, createRuntimeStore, stopOp } from '../shared/viewOp';
import { isExplainable } from './explain';
import { dropPlan, setPlan } from './explainResults';
import { bumpPageVersion, documentRow, drop as dropPage, getPage, setPage } from './resultPages';
import {
  failureOutcome,
  type RunOutcome,
  takeOpenTransaction,
  trackTransaction,
} from './transaction';

/** One result set of a run. `key` is identity and never changes while open. The strip's "Result N"
 *  label is a position that renumbers when a sibling closes, so it is not stored. `kind` separates a
 *  query-result page (resultPages.ts) from a plan result (explainResults.ts); both share the
 *  close/close-others/close-to-the-right/eviction lifecycle. */
interface ConsoleResult {
  key: string;
  rowCount: number;
  kind: 'page' | 'plan';
}

/** Outcome of the pre-run EXPLAIN batch auto-explain issues for each qualifying statement. `kind:
 *  'plans'` is the ordinary case; `worstIndex` names the plan whose overThreshold or warn-severity
 *  issue triggered the strip. The whole array is kept but only `plans[worstIndex]` is read (Show plan).
 *  `kind: 'truncated'` differs from nothing to warn about (null): a plan was too large to parse
 *  (page/chunk.go's 64 KiB MaxCellBytes), so whether it would warn is unknown and the strip says so. */
type AutoExplainPlans = Array<{ statement: string; plan: QueryPlan }>;
type AutoExplainState =
  | { kind: 'plans'; plans: AutoExplainPlans; worstIndex: number }
  | { kind: 'truncated' };

interface ConsoleViewRuntime {
  status: 'idle' | 'running' | 'error' | 'cancelled';
  error: { code: string; message: string } | null;
  opId: string | null; // the in-flight op, for the stop button
  // Op id of the pre-run auto-explain batch, tracked apart from `opId` (already the real run's future
  // id): otherwise Stop had nothing registered on the backend to cancel during the batch.
  explainOpId: string | null;
  results: ConsoleResult[]; // the last run's result sets — runtime-only, never saved (§8.4)
  activeKey: string | null; // which result set the single mounted grid shows (P40 D2)
  searchOpen: boolean; // mirrors views/{grid,documents,keyvalue}/state.ts's own flag (P40 D8)
  nextSeq: number; // per-tab monotonic result-set counter (P40 D1) — never reused
  // `${resultKey}:${docId}`, present = expanded. Runtime-only and starts collapsed, unlike a Mongo data
  // tab's persisted default-expanded state: a find() result is skimmed for shape, and hundreds of
  // expanded documents is a very tall list.
  expandedDocIds: Set<string>;
  // Set only after a run whose pre-flight EXPLAIN found something worth a warning; cleared on the next
  // run and the next document edit.
  autoExplain: AutoExplainState | null;
  // Sticky column widths keyed by column name. A console result has no addressable table/tab state,
  // and every run replaces `activeKey` with a new `pageKey` (monotonic `seq`), remounting
  // ConsoleSlickGrid.vue via `:key="pageKey"` and re-measuring, which lost widths on each run. Lives on
  // this per-tab runtime record, not per result, so it survives runs in the open tab and is discarded
  // with the runtime (tab close deletes the record). `dropResults` never touches it: a width choice is
  // not a query result.
  columnWidths: Record<string, number>;
}

function defaultRuntime(): ConsoleViewRuntime {
  return {
    status: 'idle',
    error: null,
    opId: null,
    explainOpId: null,
    results: [],
    activeKey: null,
    searchOpen: false,
    nextSeq: 0,
    expandedDocIds: new Set(),
    autoExplain: null,
    columnWidths: {},
  };
}

// `rt.expandedDocIds` is keyed `${resultKey}:${docId}`; a result's keys share one prefix (`seq` never
// repeats), so pruning by prefix touches no other result.
function pruneExpandedDocIds(rt: ConsoleViewRuntime, key: string): void {
  const prefix = `${key}:`;
  for (const id of rt.expandedDocIds) {
    if (id.startsWith(prefix)) rt.expandedDocIds.delete(id);
  }
}

/** Key for one result set. `seq` is the tab's monotonic `nextSeq`, not an array index, so a result
 *  keeps its key after an earlier sibling closes. */
export function resultPageKey(tabId: string, seq: number): string {
  return `${tabId}:result:${seq}`;
}

/** Releases everything a result retains outside its `{key, rowCount}` record: its page
 *  (resultPages.ts), document-row parse cache and expanded-doc-id entries. Every removal from
 *  `rt.results` (full clear, strip x, closeOthers/closeToTheRight, `evictOldestResults`) uses it. */
function releaseResult(rt: ConsoleViewRuntime, result: ConsoleResult): void {
  const documentRowsStore = useDocumentRowsStore();
  dropPage(result.key);
  dropPlan(result.key);
  documentRowsStore.unregisterDocumentRows(result.key);
  documentRowsStore.dropRows(result.key);
  useDocumentPageStatsStore().drop(result.key);
  pruneExpandedDocIds(rt, result.key);
}

// Append mode would otherwise retain every full decoded page of a long-lived tab until the user closed
// results or the tab. `protectedCount` is the run that just completed: only earlier runs' results are
// evicted, however many statements the new run produced.
const MAX_RESULTS_PER_TAB = 50;

function evictOldestResults(rt: ConsoleViewRuntime, protectedCount: number): void {
  const maxEvictable = rt.results.length - protectedCount;
  const overflow = Math.min(maxEvictable, rt.results.length - MAX_RESULTS_PER_TAB);
  if (overflow <= 0) return;
  for (const result of rt.results.splice(0, overflow)) releaseResult(rt, result);
}

export function setText(tabId: string, text: string): void {
  useTabsStore().patchConsoleTabState(tabId, { text });
}

export function setNewResultSet(tabId: string, on: boolean): void {
  useTabsStore().patchConsoleTabState(tabId, { newResultSet: on });
}

// A pasted 200-statement script must not become 200 EXPLAINs: auto-explain skips itself above this size.
const AUTO_EXPLAIN_MAX_STATEMENTS = 10;

function isFlaggedPlan(plan: QueryPlan): boolean {
  return plan.overThreshold || (plan.issues ?? []).some((issue) => issue.severity === 'warn');
}

// On a multi-statement Run-all, "Show plan" points at the worst offender, not the first flagged: the
// flagged plan with the highest `estimatedRowsRead`, else the first flagged index when none has an
// estimate (e.g. SQLite never reports one).
function worstFlaggedIndex(plans: AutoExplainPlans): number {
  let best = -1;
  let bestRows = -1;
  for (let i = 0; i < plans.length; i++) {
    const plan = plans[i]?.plan;
    if (!plan || !isFlaggedPlan(plan)) continue;
    if (best === -1) best = i; // the fallback, if nothing below ever beats it
    const rows = plan.estimatedRowsRead;
    if (rows != null && rows > bestRows) {
      bestRows = rows;
      best = i;
    }
  }
  return best;
}

// The connection's threshold when set, else `advanced.expensiveQueryRows`; the MCP server resolves it
// the same way, so console warning and agent refusal agree.
function thresholdRowsFor(connectionId: string | null | undefined): number {
  const record = connectionId ? useConnectionsStore().connectionRecord(connectionId) : undefined;
  return explainThresholdOf(
    record?.explainThresholdRows,
    useSettingsStore().advanced.expensiveQueryRows,
  );
}

// Filters to explainable statements and has Go (`ConsoleService.Explain`) compose, run and parse their
// EXPLAINs in one call. Returns null when there is nothing to warn about (no qualifying statement, too
// many, or the EXPLAIN call failed, swallowed), or `{kind: 'truncated'}` when a plan was too large to
// parse: unknown whether it would warn, so not folded into null.
async function autoExplainCheck(
  tab: ConsoleTabRecord,
  kind: ConnectionKind,
  statements: string[],
  opId: string,
): Promise<AutoExplainState | null> {
  if (!tab.connectionId) return null;
  if (!EXPLAIN_SUPPORTED_KINDS.has(kind)) return null;
  const explainable = statements.filter((s) => isExplainable(s));
  if (explainable.length === 0 || explainable.length > AUTO_EXPLAIN_MAX_STATEMENTS) return null;

  try {
    const result = await control.consoleExplain({
      opId,
      tabId: tab.id,
      connectionId: tab.connectionId,
      path: tab.path,
      statements: explainable,
      thresholdRows: thresholdRowsFor(tab.connectionId),
    });
    // Distinct from "nothing to warn about" — whether this statement would have warned is
    // genuinely unknown, so the strip must say so rather than silently showing nothing.
    if (result.truncated) return { kind: 'truncated' };
    const plans: AutoExplainPlans = explainable.map((statement, i) => ({
      statement,
      plan: (result.plans ?? [])[i],
    }));
    const worstIndex = worstFlaggedIndex(plans);
    return worstIndex === -1 ? null : { kind: 'plans', plans, worstIndex };
  } catch (err) {
    // An EXPLAIN failure never blocks the real run, except cancellation: Stop during this batch must
    // stop the real run too, so rethrow for `run()`'s catch.
    if (classifyLoadError(err).kind === 'cancelled') throw err;
    return null;
  }
}

// Pre-run gate split out of `run()` for cognitive complexity. Returns 'stop' when `run()` must not
// issue the real statement (batch cancelled, or tab closed/superseded in flight), else 'proceed' with
// `rt.autoExplain` set to what the batch found.
async function runAutoExplainGate(
  tab: ConsoleTabRecord,
  kind: ConnectionKind,
  rt: ConsoleViewRuntime,
  opId: string,
  statements: string[],
  isTabOpen: () => boolean,
): Promise<'proceed' | 'stop'> {
  const explainOpId = newUuid();
  rt.explainOpId = explainOpId;
  let autoExplainResult: AutoExplainState | null;
  try {
    autoExplainResult = await autoExplainCheck(tab, kind, statements, explainOpId);
  } catch (err) {
    // Only a cancellation reaches here: Stop was pressed while this batch was the only op registered,
    // so the real run must not fire. Clear by identity, not bare: an overlapping run (no `running`
    // guard between runStatement/runAll) may have stamped its own `explainOpId`, which Stop needs.
    if (rt.explainOpId === explainOpId) rt.explainOpId = null;
    applyLoadFailure(rt, opId, err, tab.id, {
      onDisconnected: () => {
        rt.status = 'idle';
      },
    });
    return 'stop';
  }
  // Same identity guard: an overlapping run's `explainOpId` must survive this clear.
  if (rt.explainOpId === explainOpId) rt.explainOpId = null;
  // Same tab-liveness check as the real execute's guard; status alone would catch a tab close, but this keeps the guards symmetric.
  if (!isTabOpen()) return 'stop';
  // Check status too: a Stop press during the batch shows only in status, not in `opId`.
  if (rt.opId !== opId || rt.status !== 'running') return 'stop';
  // Assign only after the supersession check: a superseded run's slower EXPLAIN must not overwrite
  // what the superseding run put here (including a clear to null).
  rt.autoExplain = autoExplainResult;
  return 'proceed';
}

/** Ends what closing the tab leaves open on its session, on that session's own connection. */
function endTabTransaction(tabId: string): void {
  const end = takeOpenTransaction(tabId);
  if (!end) return;
  fireAndForget(
    data.execute({
      opId: newUuid(),
      tabId,
      connectionId: end.connectionId,
      path: end.path,
      statements: end.statements,
    }),
    'rollbackClosedConsole',
  );
}

export const useConsoleViewStore = defineStore('consoleView', () => {
  // `dropAllPagesForTab` already frees this tab's `pages` entries (`rt.results` holds only
  // `{ key, rowCount }`). `dropRows(result.key)` frees the per-result document parse cache:
  // `unregisterDocumentRows` drops only the source pointer, leaving parsed trees retained under a key
  // `nextSeq` never reuses.
  const { runtime, ensureRuntime, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<ConsoleViewRuntime>(defaultRuntime, {
      onClose: (tabId, rt) => {
        // The close prompt already warned; confirming rolls the open transaction back.
        endTabTransaction(tabId);
        if (!rt) return;
        // Use the one release path every user-driven removal uses. Calling `unregisterDocumentRows`/
        // `dropRows` directly skipped `dropPage` and `dropPlan`, retaining a closed tab's decoded pages
        // and plan entries (`QueryPlan.raw` alone is tens of KB) in module maps for the process life.
        for (const result of rt.results) releaseResult(rt, result);
        // Deleting the entry detaches `rt`, which stays as is: an in-flight `run()` or `explain()` still
        // reads status 'running' and an unchanged opId. Their guards check identity against the detached
        // object, not `runtime[tabId]`, so the statement (or EXPLAIN batch) would fire server-side after
        // the tab is gone. Cancel both possible in-flight ops and flip status so each guard sees the close.
        if (rt.status === 'running') {
          if (rt.explainOpId) fireAndForget(control.opsCancel(rt.explainOpId), 'cancelExplain');
          if (rt.opId) fireAndForget(control.opsCancel(rt.opId), 'cancelQuery');
          rt.status = 'cancelled';
        }
      },
    });

  function isResultDocExpanded(tabId: string, resultKey: string, id: string): boolean {
    return runtime[tabId]?.expandedDocIds.has(`${resultKey}:${id}`) ?? false;
  }

  function resultDocExpandedIds(tabId: string, resultKey: string): string[] {
    const set = runtime[tabId]?.expandedDocIds;
    if (!set) return [];
    const prefix = `${resultKey}:`;
    const out: string[] = [];
    for (const key of set) if (key.startsWith(prefix)) out.push(key.slice(prefix.length));
    return out;
  }

  // `ConsoleSlickGrid.vue` reads and writes widths through these two, mirroring SlickGridHost.vue's
  // `currentWidths()`/`onColumnsResized` pair as far as a runtime-only result can.
  function consoleColumnWidths(tabId: string): Record<string, number> {
    return runtime[tabId]?.columnWidths ?? {};
  }

  function setConsoleColumnWidths(tabId: string, widths: Record<string, number>): void {
    ensureRuntime(tabId).columnWidths = widths;
  }

  function toggleResultDocExpanded(tabId: string, resultKey: string, id: string): void {
    const rt = ensureRuntime(tabId);
    const key = `${resultKey}:${id}`;
    if (rt.expandedDocIds.has(key)) rt.expandedDocIds.delete(key);
    else rt.expandedDocIds.add(key);
  }

  // Expand-all/collapse-all pair, as in DocumentView.vue's `setAllExpanded`, added because console
  // document results lost the cell editor dock as another way to see a whole document. That tab's map
  // means absent = expanded; this Set means absent = collapsed, so expand-all adds every id and
  // collapse-all prunes by prefix like a result close.
  function setAllResultDocsExpanded(
    tabId: string,
    resultKey: string,
    ids: string[],
    expand: boolean,
  ): void {
    const rt = ensureRuntime(tabId);
    if (!expand) {
      pruneExpandedDocIds(rt, resultKey);
      return;
    }
    for (const id of ids) rt.expandedDocIds.add(`${resultKey}:${id}`);
  }

  function dropResults(tabId: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    for (const result of rt.results) releaseResult(rt, result);
    rt.results = [];
    rt.activeKey = null;
  }

  /** Strip x: drops the result's page (so the retained-byte guard sees it freed), removes its entry,
   *  and re-selects the next result, else the previous, else none. */
  function closeResult(tabId: string, key: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    const index = rt.results.findIndex((r) => r.key === key);
    if (index === -1) return;
    releaseResult(rt, rt.results[index]);
    rt.results.splice(index, 1);
    if (rt.activeKey === key) {
      rt.activeKey = (rt.results[index] ?? rt.results[index - 1])?.key ?? null;
    }
  }

  /** Result-strip context menu, mirroring TabStrip.vue's closeOthers/closeToTheRight over one tab's
   *  results. Keeps `key` active if it survives; else re-selects the last survivor. */
  function closeOtherResults(tabId: string, key: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    const keep = rt.results.find((r) => r.key === key);
    if (!keep) return;
    for (const result of rt.results) {
      if (result.key !== key) releaseResult(rt, result);
    }
    rt.results = [keep];
    rt.activeKey = key;
  }

  function closeResultsToTheRight(tabId: string, key: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    const index = rt.results.findIndex((r) => r.key === key);
    if (index === -1) return;
    const dropped = rt.results.slice(index + 1);
    for (const result of dropped) releaseResult(rt, result);
    rt.results = rt.results.slice(0, index + 1);
    if (dropped.some((r) => r.key === rt.activeKey)) rt.activeKey = key;
  }

  /** Selects which result the single mounted grid shows. Bumps resultPages' `pageVersion`: to every
   *  reader (the find toolbar above all), a changed scope page equals a page replaced under a key. */
  function setActiveResult(tabId: string, key: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    rt.activeKey = key;
    bumpPageVersion();
  }

  /** The tab's active result page, the console's `getPage(tabId)`; the one place "which of N pages" is resolved. */
  function activePage(tabId: string): Page | null {
    const rt = runtime[tabId];
    if (!rt?.activeKey) return null;
    return getPage(rt.activeKey);
  }

  /** Pushes a plan result like `run()` pushes a page result (same append/replace toggle, eviction,
   *  close machinery). Auto-explain's "Show plan" reuses it to push an already-parsed plan. */
  function pushPlanResult(
    tabId: string,
    statement: string,
    plan: QueryPlan,
    thresholdRows: number,
  ): void {
    const tab = useTabsStore().findConsoleTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    if (!tab.state.newResultSet) dropResults(tabId);
    const key = resultPageKey(tabId, rt.nextSeq++);
    setPlan(key, { plan, statement, thresholdRows });
    rt.results.push({ key, rowCount: 0, kind: 'plan' });
    evictOldestResults(rt, 1);
    rt.activeKey = key;
  }

  // One execute() call per run, for "Run statement" (one-element array) and "Run all" (pre-split via
  // sql-split.ts): the adapter is all-or-nothing, so one op-log row and one outcome per call.
  /** Applies a run to the session's transaction state. A tab that closed mid-run found nothing to end
   *  at close, so what the run left open is ended here. */
  function recordRun(
    tabId: string,
    connectionId: string,
    path: string,
    statements: string[],
    outcome: RunOutcome,
  ): void {
    const kind = useConnectionsStore().connectionRecord(connectionId)?.kind;
    if (!kind) return;
    trackTransaction(tabId, kind, { connectionId, path }, statements, outcome);
    if (!runtime[tabId]) endTabTransaction(tabId);
  }

  async function run(tabId: string, statements: string[]): Promise<void> {
    if (statements.length === 0) return;
    const tab = useTabsStore().findConsoleTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    const opId = newUuid();
    rt.status = 'running';
    rt.opId = opId;
    rt.error = null;
    // Cleared on every new run: the next action supersedes the last.
    rt.autoExplain = null;

    // Issued and awaited before the real run, and only when the connection opted in. The query runs
    // regardless of what this finds: warn, never block.
    const connection = useConnectionsStore().connectionRecord(tab.connectionId);
    if (connection?.autoExplain) {
      const gate = await runAutoExplainGate(tab, connection.kind, rt, opId, statements, () =>
        Boolean(runtime[tabId]),
      );
      if (gate === 'stop') return;
    }

    try {
      const response = await data.execute({
        opId,
        tabId,
        connectionId: tab.connectionId,
        path: tab.path,
        statements,
      });
      // Tracked before the closed-tab guard below: the transaction lives on the session, so a run
      // that finishes after its tab closed still leaves what it left.
      recordRun(tabId, tab.connectionId, tab.path, statements, {
        transaction: response.transaction,
      });
      // The tab may have closed mid-run. `rt` still references the detached runtime, so `rt.opId !== opId`
      // misses it and every write below would leak an unreachable result (`nextSeq` never repeats).
      if (!runtime[tabId]) return;
      if (rt.opId !== opId) return; // superseded by a newer run

      // The toolbar toggle decides append vs. replace: on (default, shown unpressed) stacks each run's
      // results on the last; pressed drops earlier results so each run starts fresh.
      if (!tab.state.newResultSet) dropResults(tabId);
      const newResults = response.pages.map((page) => {
        const key = resultPageKey(tabId, rt.nextSeq++);
        setPage(key, page);
        // A document result renders through `views/shared/document/`'s row model, which resolves a
        // scope key via a registered source: this result's key is the scope, `documentRow` the source.
        if (page.kind === 'document') {
          useDocumentRowsStore().registerDocumentRows(key, (row) => documentRow(key, row));
        }
        return { key, rowCount: page.rowCount, kind: 'page' as const };
      });
      rt.results.push(...newResults);
      evictOldestResults(rt, newResults.length);
      rt.activeKey = newResults[0]?.key ?? rt.activeKey;
      useStaleDataStore().stamp(tabId, tab.connectionId);
      rt.status = 'idle';
      rt.opId = null;
    } catch (err) {
      // Statements before the one that failed ran: `BEGIN; <bad>` leaves a transaction open. Tracked
      // even when the tab closed mid-run (the close cancels the run, which then fails here).
      recordRun(tabId, tab.connectionId, tab.path, statements, failureOutcome(err));
      // Cancelled: as the data grid's stop button, previous results stay rather than blank.
      // Disconnected: `status` must leave 'running' before `unmarkHydrated` swaps ViewChrome for
      // ReconnectGate, since `running`/`canStop` read it and `onReconnectAndLoad` only calls
      // `markHydrated()`. Left 'running', Stop would come back permanently enabled (and red) on reconnect.
      applyLoadFailure(rt, opId, err, tabId, {
        onDisconnected: () => {
          rt.status = 'idle';
        },
      });
    }
  }

  function stop(tabId: string): void {
    const rt = runtime[tabId];
    // Set synchronously, not left to the promise's rejection: if the batch resolves before the cancel
    // signal arrives (no E_CANCELLED), `rt.status` would still read 'running' at `run()`'s post-await
    // guard and the expensive query would fire despite Stop.
    if (rt?.status === 'running') rt.status = 'cancelled';
    // The real run's opId is not yet registered on the backend during the batch, so cancelling only opId would no-op.
    if (rt?.explainOpId) fireAndForget(control.opsCancel(rt.explainOpId), 'cancelExplain');
    stopOp(rt);
  }

  /** The strip clears on the next run (inside `run()`) and the next document edit; ConsoleView.vue's
   *  `onDocChange` calls this beside its formatError/explainError resets. */
  function clearAutoExplain(tabId: string): void {
    const rt = runtime[tabId];
    if (rt) rt.autoExplain = null;
  }

  /** "Show plan": the plan is already parsed (needed to decide whether to warn), so this is
   *  `pushPlanResult` over the triggering plan, no second round trip. */
  function showAutoExplainPlan(tabId: string): void {
    const rt = runtime[tabId];
    const state = rt?.autoExplain;
    if (state?.kind !== 'plans') return; // 'truncated' has no plan to show
    const worst = state.plans[state.worstIndex];
    if (!worst) return;
    const tab = useTabsStore().findConsoleTab(tabId);
    pushPlanResult(tabId, worst.statement, worst.plan, thresholdRowsFor(tab?.connectionId ?? null));
  }

  /** Go composes, runs and parses `kind`'s EXPLAIN for `statement` (`ConsoleService.Explain`, op-logged,
   *  Stop-cancellable) and this pushes it as a plan result. Unlike `run()`, a failure is returned, not
   *  written to `rt.error`: silent degrade is for auto-explain only; the manual Explain button surfaces
   *  failure like Format (component-local strip, ConsoleView.vue). */
  async function explain(
    tabId: string,
    kind: ConnectionKind,
    statement: string,
  ): Promise<{ ok: true } | { ok: false; reason: string }> {
    const tab = useTabsStore().findConsoleTab(tabId);
    if (!tab?.connectionId)
      return { ok: false, reason: t('studio.console.explain.noConnection.error') };
    if (!EXPLAIN_SUPPORTED_KINDS.has(kind))
      return { ok: false, reason: t('studio.console.explain.nothingToExplain.error') };

    // Same opId/status bookkeeping as `run()`, so Explain is cancellable via Stop and shows the busy
    // state. `rt.error` stays untouched: a failure goes through the return value, not the shared strip.
    const rt = ensureRuntime(tabId);
    const opId = newUuid();
    rt.status = 'running';
    rt.opId = opId;

    try {
      const thresholdRows = thresholdRowsFor(tab.connectionId);
      const result = await control.consoleExplain({
        opId,
        tabId,
        connectionId: tab.connectionId,
        path: tab.path,
        statements: [statement],
        thresholdRows,
      });
      if (rt.opId !== opId) return { ok: true }; // superseded by a newer op — nothing left to report into
      if (result.truncated) {
        rt.status = 'idle';
        rt.opId = null;
        return { ok: false, reason: t('studio.console.plan.tooLarge.error') };
      }
      pushPlanResult(tabId, statement, (result.plans ?? [])[0], thresholdRows);
      useStaleDataStore().stamp(tabId, tab.connectionId);
      rt.status = 'idle';
      rt.opId = null;
      return { ok: true };
    } catch (err) {
      if (rt.opId === opId) {
        rt.opId = null;
        rt.status = classifyLoadError(err).kind === 'cancelled' ? 'cancelled' : 'idle';
      }
      return { ok: false, reason: errorText(err) };
    }
  }

  /** Marks shown results current for the connection's present session (reconnect; no rerun). */
  function restamp(tabId: string): void {
    const connectionId = useTabsStore().findConsoleTab(tabId)?.connectionId;
    if (connectionId) useStaleDataStore().stamp(tabId, connectionId);
  }

  /** Shown results are stale: connection gone, or produced under another connection session. */
  function isStale(tabId: string): boolean {
    const connectionId = useTabsStore().findConsoleTab(tabId)?.connectionId;
    return connectionId ? useStaleDataStore().isStale(tabId, tabId, connectionId) : false;
  }

  return {
    runtime,
    isStale,
    restamp,
    toggleSearchOpen,
    setSearchOpen,
    isResultDocExpanded,
    resultDocExpandedIds,
    consoleColumnWidths,
    setConsoleColumnWidths,
    toggleResultDocExpanded,
    setAllResultDocsExpanded,
    closeResult,
    closeOtherResults,
    closeResultsToTheRight,
    setActiveResult,
    activePage,
    run,
    stop,
    clearAutoExplain,
    showAutoExplainPlan,
    explain,
  };
});
