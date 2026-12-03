// Even with the identity-guarded explainOpId clear, nothing recorded that Stop was pressed if the
// in-flight EXPLAIN call happened to resolve
// normally before the cancel signal reached it (rather than rejecting with E_CANCELLED) — rt.status
// was still 'running', rt.opId was still this run's, so run()'s post-await guard passed and the
// real (possibly expensive) query fired anyway despite the Stop press. This drives run()/stop() end
// to end (same style as console-stop-auto-explain.spec.ts) with exactly that ordering: Stop is
// pressed while the EXPLAIN batch is in flight, and *then* the batch resolves successfully instead
// of rejecting — the real query must still never be issued.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import type { ConsoleExplainResult } from '@bindings/models.js';
import type { ConnectionSummary } from '@shared/domain/connection';
import { deferred, sleep } from '@workbench/testing/unit/async';
import { bootstrapConsole, explainResult, scanPlan } from './support/consoleHarness.ts';

const { data, control, connectionsStore, tabsStore, consoleViewStore } = await bootstrapConsole({
  control: true,
});

describe('console Stop wins even when the in-flight EXPLAIN batch resolves anyway (P12 round 2 F5)', () => {
  test('the real query is never issued once Stop has been pressed', async () => {
    const connectionId = 'conn-stop-explain-resolves';
    connectionsStore.records.push({
      id: connectionId,
      // biome-ignore lint/suspicious/noExplicitAny: a minimal fixture, not a real ConnectionSummary
      ...({ kind: 'postgres', autoExplain: true, name: 'x', color: 'blue' } as any),
    } as ConnectionSummary);
    const tabId = tabsStore.openConsoleTab(connectionId, 'db');

    const explainCall = deferred<ConsoleExplainResult>();
    const explainCalls: string[] = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real control.consoleExplain
    (control as any).consoleExplain = (req: { opId: string }) => {
      explainCalls.push(req.opId);
      return explainCall.promise;
    };
    const executeCalls: string[] = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real data.execute
    (data as any).execute = (req: { opId: string }) => {
      executeCalls.push(req.opId); // must never happen in this test
      return new Promise(() => {});
    };

    const running = consoleViewStore.run(tabId, ['SELECT * FROM big']);
    await sleep(10);
    expect(consoleViewStore.runtime[tabId]?.explainOpId).not.toBeNull();

    consoleViewStore.stop(tabId);
    // Set synchronously, not left to the batch's own eventual rejection.
    expect(consoleViewStore.runtime[tabId]?.status).toBe('cancelled');

    // The batch resolves successfully instead of rejecting with E_CANCELLED — the race finding #5
    // describes: the cancel signal lost to the backend actually finishing the EXPLAIN in time.
    explainCall.resolve(explainResult(scanPlan(1)));
    await running;

    expect(explainCalls).toHaveLength(1);
    expect(executeCalls).toHaveLength(0); // the real run's own execute() must never have fired
    expect(consoleViewStore.runtime[tabId]?.status).toBe('cancelled');
    expect(consoleViewStore.runtime[tabId]?.autoExplain).toBeNull();
  });
});
