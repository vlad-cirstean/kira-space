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

/**
 * One result set of a run. `key` is fixed identity; "Result N" renumbers, so is not stored. `kind`
 * separates a page from a plan.
 */
interface ConsoleResult {
  key: string;
  rowCount: number;
  kind: 'page' | 'plan';
}

/**
 * Pre-run EXPLAIN outcome. `'plans'`: `worstIndex` names the plan that triggered the strip.
 * `'truncated'`: a plan exceeded the 64 KiB parse limit, so warning is unknown.
 */
type AutoExplainPlans = Array<{ statement: string; plan: QueryPlan }>;
type AutoExplainState =
  | { kind: 'plans'; plans: AutoExplainPlans; worstIndex: number }
  | { kind: 'truncated' };

interface ConsoleViewRuntime {
  status: 'idle' | 'running' | 'error' | 'cancelled';
  error: { code: string; message: string } | null;
  opId: string | null; // the in-flight op, for the stop button
  // Pre-run auto-explain op id, apart from `opId` (the real run's future id): else Stop had nothing
  // registered to cancel during the batch.
  explainOpId: string | null;
  results: ConsoleResult[]; // the last run's result sets, runtime-only, never saved
  activeKey: string | null; // which result set the single mounted grid shows
  searchOpen: boolean; // mirrors views/{grid,documents,keyvalue}/state.ts's flag
  nextSeq: number; // per-tab monotonic result-set counter, never reused
  // `${resultKey}:${docId}`, present = expanded. Runtime-only, starts collapsed: hundreds of
  // expanded documents is very tall.
  expandedDocIds: Set<string>;
  // Set after a run whose pre-flight EXPLAIN found a warning; cleared on the next run and document
  // edit.
  autoExplain: AutoExplainState | null;
  // Sticky column widths by name: each run remounts ConsoleSlickGrid.vue, which lost them.
  // `dropResults` keeps it: a width is not a result.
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

// Keys share one `${resultKey}:` prefix (`seq` never repeats), so pruning by prefix touches no
// other result.
function pruneExpandedDocIds(rt: ConsoleViewRuntime, key: string): void {
  const prefix = `${key}:`;
  for (const id of rt.expandedDocIds) {
    if (id.startsWith(prefix)) rt.expandedDocIds.delete(id);
  }
}

/**
 * Key for one result set. `seq` is the monotonic `nextSeq`, not an array index, so a key survives
 * an earlier sibling closing.
 */
export function resultPageKey(tabId: string, seq: number): string {
  return `${tabId}:result:${seq}`;
}

/**
 * Releases all a result retains beyond its `{key, rowCount}` record: page, document parse cache,
 * expanded ids. Every `rt.results` removal uses it.
 */
function releaseResult(rt: ConsoleViewRuntime, result: ConsoleResult): void {
  const documentRowsStore = useDocumentRowsStore();
  dropPage(result.key);
  dropPlan(result.key);
  documentRowsStore.unregisterDocumentRows(result.key);
  documentRowsStore.dropRows(result.key);
  useDocumentPageStatsStore().drop(result.key);
  pruneExpandedDocIds(rt, result.key);
}

// Append mode would retain every page of a long-lived tab. `protectedCount` is the run just
// completed: only earlier runs' results are evicted.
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

// A pasted 200-statement script must not become 200 EXPLAINs.
const AUTO_EXPLAIN_MAX_STATEMENTS = 10;

function isFlaggedPlan(plan: QueryPlan): boolean {
  return plan.overThreshold || (plan.issues ?? []).some((issue) => issue.severity === 'warn');
}

// On a multi-statement Run-all, "Show plan" points at the flagged plan with the highest
// `estimatedRowsRead`, else the first flagged (SQLite reports no estimate).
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

// The connection's threshold, else `advanced.expensiveQueryRows`; the MCP server resolves it the
// same, so warning and agent refusal agree.
function thresholdRowsFor(connectionId: string | null | undefined): number {
  const record = connectionId ? useConnectionsStore().connectionRecord(connectionId) : undefined;
  return explainThresholdOf(
    record?.explainThresholdRows,
    useSettingsStore().advanced.expensiveQueryRows,
  );
}

// Go (`ConsoleService.Explain`) composes, runs and parses the EXPLAINs. Null when nothing warrants
// a warning; `{kind: 'truncated'}` when a plan was too large to parse.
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
    // Not "nothing to warn about": whether it would have warned is unknown, so the strip says so.
    if (result.truncated) return { kind: 'truncated' };
    const plans: AutoExplainPlans = explainable.map((statement, i) => ({
      statement,
      plan: (result.plans ?? [])[i],
    }));
    const worstIndex = worstFlaggedIndex(plans);
    return worstIndex === -1 ? null : { kind: 'plans', plans, worstIndex };
  } catch (err) {
    // An EXPLAIN failure never blocks the real run, except cancellation: Stop must stop the real
    // run too, so rethrow for `run()`'s catch.
    if (classifyLoadError(err).kind === 'cancelled') throw err;
    return null;
  }
}

// Pre-run gate: 'stop' when `run()` must not issue the statement (cancelled, tab closed or
// superseded), else 'proceed'.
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
    // Only cancellation (Stop) reaches here. Clear by identity: an overlapping run may have stamped
    // its own `explainOpId`.
    if (rt.explainOpId === explainOpId) rt.explainOpId = null;
    applyLoadFailure(rt, opId, err, tab.id, {
      onDisconnected: () => {
        rt.status = 'idle';
      },
    });
    return 'stop';
  }
  if (rt.explainOpId === explainOpId) rt.explainOpId = null;
  if (!isTabOpen()) return 'stop';
  // Check status too: Stop during the batch shows only in status, not `opId`.
  if (rt.opId !== opId || rt.status !== 'running') return 'stop';
  // Assign only after the supersession check: a superseded run's slower EXPLAIN must not overwrite
  // its successor's value.
  rt.autoExplain = autoExplainResult;
  return 'proceed';
}

/** Ends what closing the tab leaves open on its session. */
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
  // `dropAllPagesForTab` frees `pages`; `dropRows(result.key)` frees the parse cache, which
  // `unregisterDocumentRows` leaves under a never-reused key.
  const { runtime, ensureRuntime, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<ConsoleViewRuntime>(defaultRuntime, {
      onClose: (tabId, rt) => {
        endTabTransaction(tabId);
        if (!rt) return;
        // Use the shared release path: calling `unregisterDocumentRows`/`dropRows` directly skipped
        // `dropPage`/`dropPlan`, retaining a closed tab's pages and plans.
        for (const result of rt.results) releaseResult(rt, result);
        // Deleting the entry detaches `rt`: in-flight `run()`/`explain()` guards compare against
        // the detached object. Cancel both ops and flip status so they see the close.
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

  // `ConsoleSlickGrid.vue` reads and writes widths through these two.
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

  // Like DocumentView.vue's `setAllExpanded`, but absent = collapsed: expand-all adds every id,
  // collapse-all prunes by prefix.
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

  /**
   * Strip x: drops the result's page (the retained-byte guard sees it freed), removes the entry,
   * selects the next result, else previous, else none.
   */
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

  /**
   * Result-strip menu, like TabStrip.vue's closeOthers/closeToTheRight. Keeps `key` active if it
   * survives, else the last survivor.
   */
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

  /**
   * Selects the result the single mounted grid shows. Bumps `pageVersion`: readers (the find
   * toolbar) see a changed scope page as a replaced page.
   */
  function setActiveResult(tabId: string, key: string): void {
    const rt = runtime[tabId];
    if (!rt) return;
    rt.activeKey = key;
    bumpPageVersion();
  }

  /** The tab's active result page; the one place "which of N pages" is resolved. */
  function activePage(tabId: string): Page | null {
    const rt = runtime[tabId];
    if (!rt?.activeKey) return null;
    return getPage(rt.activeKey);
  }

  /** Pushes a plan result like `run()` pushes a page (same append/replace, eviction, close). */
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

  // One execute() per run: the adapter is all-or-nothing, so one op-log row per call. Ends what the
  // run left open if the tab closed.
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
    rt.autoExplain = null;

    // Awaited before the real run, only when the connection opted in. The query runs regardless:
    // warn, never block.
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
      // Tracked before the closed-tab guard: the transaction lives on the session, so a run
      // finishing after close still leaves it.
      recordRun(tabId, tab.connectionId, tab.path, statements, {
        transaction: response.transaction,
      });
      // The tab may have closed mid-run: `rt` is the detached runtime, so `rt.opId !== opId` misses
      // it and writes below would leak results.
      if (!runtime[tabId]) return;
      if (rt.opId !== opId) return; // superseded by a newer run

      // The toolbar toggle picks append vs. replace: on (default) stacks results; pressed drops
      // earlier ones.
      if (!tab.state.newResultSet) dropResults(tabId);
      const newResults = response.pages.map((page) => {
        const key = resultPageKey(tabId, rt.nextSeq++);
        setPage(key, page);
        // A document result renders through `views/shared/document/`'s row model, which resolves a
        // scope key via a registered source: this key, `documentRow`.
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
      // Statements before the failure ran: `BEGIN; <bad>` leaves a transaction open. Tracked even
      // if the tab closed mid-run.
      recordRun(tabId, tab.connectionId, tab.path, statements, failureOutcome(err));
      // Cancelled: results stay. Disconnected: `status` must leave 'running' before
      // `unmarkHydrated` swaps in ReconnectGate, or Stop stays enabled on reconnect.
      applyLoadFailure(rt, opId, err, tabId, {
        onDisconnected: () => {
          rt.status = 'idle';
        },
      });
    }
  }

  function stop(tabId: string): void {
    const rt = runtime[tabId];
    // Set synchronously: if the batch resolves before the cancel arrives, `run()`'s post-await
    // guard would read 'running' and fire despite Stop.
    if (rt?.status === 'running') rt.status = 'cancelled';
    // The real run's opId is not registered during the batch, so cancelling only it would no-op.
    if (rt?.explainOpId) fireAndForget(control.opsCancel(rt.explainOpId), 'cancelExplain');
    stopOp(rt);
  }

  /**
   * The strip clears on the next run and document edit; ConsoleView.vue's `onDocChange` calls this.
   */
  function clearAutoExplain(tabId: string): void {
    const rt = runtime[tabId];
    if (rt) rt.autoExplain = null;
  }

  /** "Show plan": `pushPlanResult` over the already-parsed plan, no second round trip. */
  function showAutoExplainPlan(tabId: string): void {
    const rt = runtime[tabId];
    const state = rt?.autoExplain;
    if (state?.kind !== 'plans') return; // 'truncated' has no plan to show
    const worst = state.plans[state.worstIndex];
    if (!worst) return;
    const tab = useTabsStore().findConsoleTab(tabId);
    pushPlanResult(tabId, worst.statement, worst.plan, thresholdRowsFor(tab?.connectionId ?? null));
  }

  /**
   * Go composes, runs and parses the EXPLAIN (op-logged, Stop-cancellable). A failure is returned,
   * not written to `rt.error`: silent degrade is for auto-explain only.
   */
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

    // Same opId/status bookkeeping as `run()`, so Stop cancels it. `rt.error` stays untouched:
    // failures go through the return value.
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
      if (rt.opId !== opId) return { ok: true }; // superseded by a newer op, nothing to report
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

  function restamp(tabId: string): void {
    const connectionId = useTabsStore().findConsoleTab(tabId)?.connectionId;
    if (connectionId) useStaleDataStore().stamp(tabId, connectionId);
  }

  /** Shown results are stale: connection gone, or produced under another session. */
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
