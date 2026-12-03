// run() must check that the tab still exists after the await, not only `rt.opId`/`rt.status`.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import type { ConsoleExplainResult } from '@bindings/models.js';
import type { ConnectionSummary } from '@shared/domain/connection';
import type { ExecuteResponse } from '@shared/protocol/dataOps';
import type { Page } from '@shared/protocol/page';
import { cleanupTabRuntime } from '@workbench/state/tabRuntime';
import { deferred, sleep } from '@workbench/testing/unit/async';
import { bootstrapConsole } from './support/consoleHarness.ts';

const { data, control, connectionsStore, tabsStore, consoleViewStore } = await bootstrapConsole({
  control: true,
});
const { resultPageKey } = await import('../../../frontend/src/studio/views/console/state');
const { getPage } = await import('../../../frontend/src/studio/views/console/resultPages');

function fakePage(): Page {
  // biome-ignore lint/suspicious/noExplicitAny: minimal fake page, run() only reads kind/rowCount
  return { kind: 'tabular', rowCount: 0 } as any;
}

describe('console run() after the tab closes mid-run (P12 round 2 finding #3)', () => {
  test('the in-flight result is never written once the tab is gone', async () => {
    const tabId = tabsStore.openConsoleTab('conn-close-mid-run', 'db');
    const call = deferred<ExecuteResponse>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real data.execute
    (data as any).execute = (): Promise<ExecuteResponse> => call.promise;

    const running = consoleViewStore.run(tabId, ['SELECT 1']);
    await Promise.resolve(); // let run() reach the await inside data.execute

    cleanupTabRuntime(tabId); // the real closeTab-time signal — deletes runtime[tabId]
    expect(consoleViewStore.runtime[tabId]).toBeUndefined();

    call.resolve({ pages: [fakePage()] });
    await running;

    expect(consoleViewStore.runtime[tabId]).toBeUndefined();
    // The leaked key run() would otherwise have written under, had it ignored the closed tab.
    expect(getPage(resultPageKey(tabId, 0))).toBeNull();
  });
});

// Drives the same auto-explain race console-stop-auto-explain.spec.ts covers for a Stop press, but
// for a tab close instead.
describe('console run() closed mid auto-explain (P108 Part 11 F1)', () => {
  test('cancels the EXPLAIN batch and the real statement never fires', async () => {
    const connectionId = 'conn-close-mid-auto-explain';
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
    const cancelledOpIds: string[] = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real control.opsCancel
    (control as any).opsCancel = (opId: string) => {
      cancelledOpIds.push(opId);
      return Promise.resolve(true);
    };

    const running = consoleViewStore.run(tabId, ['SELECT * FROM big']);
    await sleep(10); // let run() reach the EXPLAIN batch's own await
    const explainOpId = consoleViewStore.runtime[tabId]?.explainOpId as string;
    const runOpId = consoleViewStore.runtime[tabId]?.opId as string;
    expect(explainOpId).toBeTruthy();

    cleanupTabRuntime(tabId); // the real closeTab-time signal, fired while EXPLAIN is in flight
    expect(consoleViewStore.runtime[tabId]).toBeUndefined();
    // Cleanup must cancel both ops, same as a Stop press (console-stop-auto-explain.spec.ts) —
    // not just delete the runtime entry and leave the backend op running.
    expect(cancelledOpIds).toEqual([explainOpId, runOpId]);

    explainCall.resolve({ plans: [], truncated: false }); // the EXPLAIN batch settles after the tab is already gone
    await running;

    // The real statement must never fire: only the EXPLAIN batch's own call happened.
    expect(explainCalls).toEqual([explainOpId]);
    expect(executeCalls).toEqual([]);
    expect(getPage(resultPageKey(tabId, 0))).toBeNull();
  });
});

describe('console run() that opens a transaction after its tab closed', () => {
  async function runClosedMidRun(
    connectionId: string,
    settle: (call: ReturnType<typeof deferred<ExecuteResponse>>) => void,
  ): Promise<string[][]> {
    connectionsStore.records.push({
      id: connectionId,
      // biome-ignore lint/suspicious/noExplicitAny: a minimal fixture, not a real ConnectionSummary
      ...({ kind: 'postgres', name: 'x', color: 'blue' } as any),
    } as ConnectionSummary);
    const tabId = tabsStore.openConsoleTab(connectionId, 'db');
    const call = deferred<ExecuteResponse>();
    const sent: string[][] = [];
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real data.execute
    (data as any).execute = (req: { statements: string[] }): Promise<ExecuteResponse> => {
      sent.push(req.statements);
      return sent.length === 1 ? call.promise : Promise.resolve({ pages: [] });
    };
    // biome-ignore lint/suspicious/noExplicitAny: a minimal stub, not the real control.opsCancel
    (control as any).opsCancel = () => Promise.resolve();

    const running = consoleViewStore.run(tabId, ['BEGIN', 'INSERT INTO t VALUES (1)']);
    await Promise.resolve();
    cleanupTabRuntime(tabId);
    expect(sent).toHaveLength(1);
    settle(call);
    await running;
    await sleep(0);
    return sent;
  }

  test('a run that finishes with the transaction open is rolled back', async () => {
    const sent = await runClosedMidRun('conn-tx-after-close-ok', (call) =>
      call.resolve({ pages: [], transaction: 'open' }),
    );
    expect(sent).toEqual([['BEGIN', 'INSERT INTO t VALUES (1)'], ['ROLLBACK']]);
  });

  test('a run that fails with the transaction open is rolled back', async () => {
    const sent = await runClosedMidRun('conn-tx-after-close-fail', (call) =>
      call.reject(
        Object.assign(new Error('cancelled'), {
          code: 'E_CANCELLED',
          details: { statementIndex: 1, inTransaction: true },
        }),
      ),
    );
    expect(sent).toEqual([['BEGIN', 'INSERT INTO t VALUES (1)'], ['ROLLBACK']]);
  });

  test('a run that leaves nothing open sends no rollback', async () => {
    const sent = await runClosedMidRun('conn-tx-after-close-idle', (call) =>
      call.resolve({ pages: [], transaction: 'idle' }),
    );
    expect(sent).toEqual([['BEGIN', 'INSERT INTO t VALUES (1)']]);
  });
});
