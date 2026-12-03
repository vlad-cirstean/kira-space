// run() used to write `rt.autoExplain = await autoExplainCheck(...)`
// *before* checking whether this run had been superseded — so a superseded, slower run's own
// EXPLAIN result could land after the run that superseded it had already finished and
// cleared/repopulated rt.autoExplain, silently overwriting it with a warning for a statement that
// was never the one executed (its own "Show plan" action would show a plan for a
// statement that was never run as the current result set). This drives run() end to end (same
// style as console-result-cap.spec.ts/console-stop-auto-explain.spec.ts) with the exact
// interleaving: a slow, wide-scan run (A) started first, then superseded by
// a fast, non-explainable run (B) whose own explain check resolves — and finishes entirely —
// before A's slow EXPLAIN finally settles.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import type { ConsoleExplainResult } from '@bindings/models.js';
import type { ConnectionSummary } from '@shared/domain/connection';
import type { ExecuteResponse } from '@shared/protocol/dataOps';
import type { Page } from '@shared/protocol/page';
import { deferred, sleep } from '@workbench/testing/unit/async';
import { bootstrapConsole, explainResult, scanPlan } from './support/consoleHarness.ts';

const { data, control, connectionsStore, tabsStore, consoleViewStore } = await bootstrapConsole({
  control: true,
});

// A plan whose lone Seq Scan estimate clears the default 100,000-row threshold, so autoExplainCheck warns.
const WIDE_SCAN_PLAN = scanPlan(999_999);

function fakeResultPage(): Page {
  // biome-ignore lint/suspicious/noExplicitAny: minimal fake page, real run() only reads kind/rowCount
  return { kind: 'tabular', rowCount: 0 } as any;
}

describe('console auto-explain: a superseded run must not overwrite the current warning (P12 round 1 F6)', () => {
  test('a slow wide-scan run resolving after a fast cheap run leaves the cheap run own state alone', async () => {
    const connectionId = 'conn-auto-explain-race';
    connectionsStore.records.push({
      id: connectionId,
      // biome-ignore lint/suspicious/noExplicitAny: a minimal fixture, not a real ConnectionSummary
      ...({ kind: 'postgres', autoExplain: true, name: 'x', color: 'blue' } as any),
    } as ConnectionSummary);
    const tabId = tabsStore.openConsoleTab(connectionId, 'db');

    const explainCalls: Array<{ resolve: (r: ConsoleExplainResult) => void }> = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real control.consoleExplain
    (control as any).consoleExplain = () => {
      const d = deferred<ConsoleExplainResult>();
      explainCalls.push({ resolve: d.resolve });
      return d.promise;
    };
    const runCalls: Array<{ resolve: (r: ExecuteResponse) => void }> = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real data.execute
    (data as any).execute = () => {
      const d = deferred<ExecuteResponse>();
      runCalls.push({ resolve: d.resolve });
      return d.promise;
    };

    // Run A: explainable, slow — its own EXPLAIN batch is issued but deliberately left unresolved.
    const runA = consoleViewStore.run(tabId, ['SELECT * FROM big']);
    await sleep(10);
    expect(explainCalls).toHaveLength(1); // A's own EXPLAIN batch, in flight
    expect(runCalls).toHaveLength(0);

    // Run B: not explainable (isExplainable requires a leading SELECT/WITH) — its own explain
    // check resolves null with no consoleExplain call at all, so it reaches the real run
    // immediately, superseding A.
    const runB = consoleViewStore.run(tabId, ['UPDATE big SET x = 1']);
    await sleep(10);
    expect(explainCalls).toHaveLength(1);
    expect(runCalls).toHaveLength(1); // B's own real run
    runCalls[0]?.resolve({ pages: [fakeResultPage()] });
    await runB;

    expect(consoleViewStore.runtime[tabId]?.status).toBe('idle');
    expect(consoleViewStore.runtime[tabId]?.autoExplain).toBeNull(); // B was never explainable — nothing to warn about

    // A's slow EXPLAIN finally settles, long after B has already finished and shown its own
    // (warning-free) state — this must not resurrect a warning for a statement that never ran.
    explainCalls[0]?.resolve(explainResult(WIDE_SCAN_PLAN));
    await runA;

    expect(consoleViewStore.runtime[tabId]?.autoExplain).toBeNull();
    expect(runCalls).toHaveLength(1); // A's own real run must never have been issued either
  });
});
