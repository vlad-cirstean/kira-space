import '@workbench/testing/unit/window';

import { afterEach, describe, expect, test } from 'bun:test';
import type { GrpcCallEvent, GrpcCallResultWire, GrpcSchemaWire } from '@shared/domain/grpc';
import { deferred, sleep } from '@workbench/testing/unit/async';
import { setActivePinia } from 'pinia';
import { effectScope, isReactive } from 'vue';
import { pinia } from '../../../frontend/src/state/pinia';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/studio/bridge/control');
(control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = () => Promise.resolve();
const { openGrpcRequestTab, patchGrpcRequestTabState } = await import(
  '../../../frontend/src/studio/api/tabs'
);
const { useGrpcRequestViewStore } = await import(
  '../../../frontend/src/studio/views/grpcrequest/state'
);
const { useGrpcHistoryList } = await import(
  '../../../frontend/src/studio/views/grpcrequest/history'
);
const { findGrpcRequestTab } = await import('../../../frontend/src/studio/api/tabs');
const { grpcSchemaKey, grpcSchemaSourceFor } = await import(
  '../../../frontend/src/studio/views/grpcrequest/schemaQuery'
);
const { queryClient } = await import('@workbench/state/queryClient');
const grpcRequestViewStore = useGrpcRequestViewStore();

// call()'s pre-flight loads the tree and environments; unstubbed they never settle in this harness.
(
  control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
).variablesListEnvironments = async () => [];
(control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
  async () => ({ collections: [], items: [] });

const originalGrpcCall = control.grpcCall;
const originalGrpcHistoryList = control.grpcHistoryList;
afterEach(() => {
  control.grpcCall = originalGrpcCall;
  control.grpcHistoryList = originalGrpcHistoryList;
});

// Counts how many times the gRPC call-history list query fetches — the direct, observable signature
// of noteGrpcCallRecorded firing.
let historyListCalls = 0;
// biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcHistoryList
(control as any).grpcHistoryList = async () => {
  historyListCalls++;
  return [];
};

// Captured once, at module scope, so every test below (and any earlier spec file's own call() in
// this shared bun test process) shares the same captured callback rather than each expecting its
// own fresh registration.
let capturedCallback: ((event: GrpcCallEvent) => void) | null = null;
// biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real onGrpcCall
(control as any).onGrpcCall = (cb: (event: GrpcCallEvent) => void) => {
  capturedCallback = cb;
  return () => {};
};

function streamingSchema(): GrpcSchemaWire {
  return {
    services: [
      {
        name: 'Svc',
        fullName: 'Svc',
        methods: [
          {
            name: 'Stream',
            fullName: 'Svc/Stream',
            clientStreaming: false,
            serverStreaming: true,
            inputType: '.Req',
            outputType: '.Resp',
            requestTemplate: '{}',
          },
        ],
      },
    ],
    mode: 'proto',
    warnings: [],
  };
}

function terminalResult(): GrpcCallResultWire {
  return {
    code: 0,
    codeName: 'OK',
    statusMessage: '',
    elapsedMs: 5,
    header: [],
    trailer: [],
    messageCount: 2,
    messageBytes: 20,
  };
}

function setUpStreamingTab(): string {
  const id = openGrpcRequestTab();
  patchGrpcRequestTabState(id, { service: 'Svc', method: 'Stream', responsePane: 'history' });
  const tab = findGrpcRequestTab(id) as NonNullable<ReturnType<typeof findGrpcRequestTab>>;
  effectScope().run(() => useGrpcHistoryList(() => tab));
  queryClient.setQueryData(grpcSchemaKey(grpcSchemaSourceFor(tab)), streamingSchema());
  historyListCalls = 0;
  return id;
}

describe("a server-streaming call's terminal event race (F5)", () => {
  test('the control-plane response arriving before the terminal event does not lose the trailing batch', async () => {
    const id = setUpStreamingTab();
    await sleep(); // the observer's own initial list fetch is not the signal under test
    historyListCalls = 0;

    const grpcCallDeferred = deferred<GrpcCallResultWire>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = () => grpcCallDeferred.promise;

    const callPromise = grpcRequestViewStore.call(id);
    // Wait a tick so call() has run its synchronous setup (subscribing, setting opId/lastCallId)
    // and reached the awaited control.grpcCall.
    await Promise.resolve();
    await Promise.resolve();

    const opId = grpcRequestViewStore.runtime[id]?.opId;
    expect(opId).toBeTruthy();

    // The control-plane response lands FIRST — the reverse of the order the code used to assume.
    grpcCallDeferred.resolve(terminalResult());
    await callPromise;
    expect(grpcRequestViewStore.runtime[id]?.opId).toBeNull();
    expect(grpcRequestViewStore.runtime[id]?.status).toBe('idle');

    // The terminal event — carrying the trailing batch — is delivered only now, after opId has
    // already been cleared.
    expect(capturedCallback).not.toBeNull();
    capturedCallback?.({
      callId: opId as string,
      seq: 0,
      messages: [
        { seq: 0, json: '{"n":0}', wireBytes: 10, offsetMs: 1 },
        { seq: 1, json: '{"n":1}', wireBytes: 10, offsetMs: 2 },
      ],
      done: true,
      status: terminalResult(),
    });

    // The fix: the event is still matched (via lastCallId, which opId-clearing does not touch)
    // and its messages are applied — this is exactly what used to be silently dropped.
    expect(grpcRequestViewStore.runtime[id]?.messages).toHaveLength(2);
    expect(grpcRequestViewStore.runtime[id]?.trueMessageCount).toBe(2);
    expect(grpcRequestViewStore.runtime[id]?.messageBytes).toBe(20);

    // `notifiedCallId` must have deduped them to exactly one history list fetch.
    expect(historyListCalls).toBe(1);
  });

  test('the terminal event arriving before the control-plane response still works (the order the code always handled)', async () => {
    const id = setUpStreamingTab();

    const grpcCallDeferred = deferred<GrpcCallResultWire>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = () => grpcCallDeferred.promise;

    const callPromise = grpcRequestViewStore.call(id);
    await Promise.resolve();
    await Promise.resolve();
    const opId = grpcRequestViewStore.runtime[id]?.opId;

    capturedCallback?.({
      callId: opId as string,
      seq: 0,
      messages: [{ seq: 0, json: '{"n":0}', wireBytes: 10, offsetMs: 1 }],
      done: true,
      status: terminalResult(),
    });
    expect(grpcRequestViewStore.runtime[id]?.opId).toBeNull();
    expect(grpcRequestViewStore.runtime[id]?.messages).toHaveLength(1);

    grpcCallDeferred.resolve(terminalResult());
    await callPromise;

    // The return path's own supersession guard bails out — the event already finalized this call.
    expect(grpcRequestViewStore.runtime[id]?.messages).toHaveLength(1);
  });
});

describe('live-stream message buffer (P21 round 2 performance finding 6)', () => {
  test('an arriving message is not itself made reactive', async () => {
    const id = setUpStreamingTab();
    const grpcCallDeferred = deferred<GrpcCallResultWire>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = () => grpcCallDeferred.promise;
    const callPromise = grpcRequestViewStore.call(id);
    await Promise.resolve();
    await Promise.resolve();
    const opId = grpcRequestViewStore.runtime[id]?.opId as string;

    capturedCallback?.({
      callId: opId,
      seq: 0,
      messages: [{ seq: 0, json: '{"n":0}', wireBytes: 10, offsetMs: 1 }],
      done: false,
    });

    expect(isReactive(grpcRequestViewStore.runtime[id]?.messages[0])).toBe(false);

    grpcCallDeferred.resolve(terminalResult());
    await callPromise;
  });

  // 10_000 (MAX_LIVE_MESSAGES) is state.ts's own private constant — restated here as a literal
  // rather than imported.
  test('crossing the cap trims back to exactly the cap', async () => {
    const id = setUpStreamingTab();
    const grpcCallDeferred = deferred<GrpcCallResultWire>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = () => grpcCallDeferred.promise;
    const callPromise = grpcRequestViewStore.call(id);
    await Promise.resolve();
    await Promise.resolve();
    const opId = grpcRequestViewStore.runtime[id]?.opId as string;

    let seq = 0;
    function pushBatch(n: number): void {
      const messages = Array.from({ length: n }, () => ({
        seq: seq++,
        json: '{}',
        wireBytes: 1,
        offsetMs: 0,
      }));
      capturedCallback?.({ callId: opId, seq: 0, messages, done: false });
    }

    for (let i = 0; i < 156; i++) pushBatch(64); // 156 * 64 = 9 984
    pushBatch(16); // exactly 10 000 — right at the cap, no trim triggered yet
    expect(grpcRequestViewStore.runtime[id]?.messages.length).toBe(10_000);

    pushBatch(1); // crosses the cap: this is the splice this test pins
    expect(grpcRequestViewStore.runtime[id]?.messages.length).toBe(10_000);
    expect(grpcRequestViewStore.runtime[id]?.trueMessageCount).toBe(10_001);

    grpcCallDeferred.resolve(terminalResult());
    await callPromise;
  });
});

// Cancel it, then mark everything stale, so the pre-flight below refetches through this file's
// stubs.
async function resetSharedQueries(): Promise<void> {
  await queryClient.cancelQueries();
  await queryClient.invalidateQueries({ refetchType: 'none' });
}

describe('call() pre-flight (P168 Part 10 F21)', () => {
  test('a closed tab or a Stop during pre-flight issues no call', async () => {
    const gate = deferred<Awaited<ReturnType<typeof control.variablesListEnvironments>>>();
    const original = control.variablesListEnvironments;
    (
      control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
    ).variablesListEnvironments = () => gate.promise;
    await resetSharedQueries();
    let called = 0;
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = async () => {
      called++;
      return terminalResult();
    };

    try {
      const closedTab = setUpStreamingTab();
      const stoppedTab = setUpStreamingTab();
      const closed = grpcRequestViewStore.call(closedTab);
      const stopped = grpcRequestViewStore.call(stoppedTab);
      await Promise.resolve();

      const { useTabsStore } = await import('../../../frontend/src/state/tabs');
      // dropTabs, not closeTab: the tab holds a method, so closeTab would ask to discard first.
      useTabsStore().dropTabs([closedTab]);
      grpcRequestViewStore.stop(stoppedTab);
      expect(grpcRequestViewStore.runtime[stoppedTab]?.status).toBe('cancelled');

      gate.resolve([]);
      await Promise.all([closed, stopped]);
      expect(called).toBe(0);
      expect(grpcRequestViewStore.runtime[closedTab]).toBeUndefined();
    } finally {
      (
        control as unknown as {
          variablesListEnvironments: typeof control.variablesListEnvironments;
        }
      ).variablesListEnvironments = original;
    }
  });

  test('a failed pre-flight load surfaces as an error and a retry can call', async () => {
    await resetSharedQueries();
    const id = setUpStreamingTab();
    let failing = true;
    (
      control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
    ).variablesListEnvironments = async () => {
      if (failing) throw new Error('bridge down');
      return [];
    };
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = async () => terminalResult();

    await grpcRequestViewStore.call(id);
    expect(grpcRequestViewStore.runtime[id]?.status).toBe('error');
    expect(grpcRequestViewStore.runtime[id]?.opId).toBeNull();

    failing = false;
    await grpcRequestViewStore.call(id);
    expect(grpcRequestViewStore.runtime[id]?.status).toBe('idle');
  });
});
