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
const { provideEnvironments } = await import('../../../frontend/src/environments/seam');
provideEnvironments();

(
  control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
).variablesListEnvironments = async () => [];
(
  control as unknown as { environmentsEffective: typeof control.environmentsEffective }
).environmentsEffective = async () => [];
(control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
  async () => ({ collections: [], items: [] });

const originalGrpcCall = control.grpcCall;
const originalGrpcHistoryList = control.grpcHistoryList;
afterEach(() => {
  control.grpcCall = originalGrpcCall;
  control.grpcHistoryList = originalGrpcHistoryList;
});

let historyListCalls = 0;
// biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcHistoryList
(control as any).grpcHistoryList = async () => {
  historyListCalls++;
  return [];
};

// Captured once at module scope so every test shares one callback.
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
    await sleep();
    historyListCalls = 0;

    const grpcCallDeferred = deferred<GrpcCallResultWire>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real grpcCall
    (control as any).grpcCall = () => grpcCallDeferred.promise;

    const callPromise = grpcRequestViewStore.call(id);
    await Promise.resolve();
    await Promise.resolve();

    const opId = grpcRequestViewStore.runtime[id]?.opId;
    expect(opId).toBeTruthy();

    // The control-plane response lands first, the reverse of the order the code once assumed.
    grpcCallDeferred.resolve(terminalResult());
    await callPromise;
    expect(grpcRequestViewStore.runtime[id]?.opId).toBeNull();
    expect(grpcRequestViewStore.runtime[id]?.status).toBe('idle');

    // The terminal event, with the trailing batch, arrives only after opId was cleared.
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

    // The event still matches via lastCallId, so its messages apply; a silent drop is the bug.
    expect(grpcRequestViewStore.runtime[id]?.messages).toHaveLength(2);
    expect(grpcRequestViewStore.runtime[id]?.trueMessageCount).toBe(2);
    expect(grpcRequestViewStore.runtime[id]?.messageBytes).toBe(20);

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

  // 10_000 (MAX_LIVE_MESSAGES) is state.ts's private constant, restated.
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

    for (let i = 0; i < 156; i++) pushBatch(64);
    pushBatch(16);
    expect(grpcRequestViewStore.runtime[id]?.messages.length).toBe(10_000);

    pushBatch(1);
    expect(grpcRequestViewStore.runtime[id]?.messages.length).toBe(10_000);
    expect(grpcRequestViewStore.runtime[id]?.trueMessageCount).toBe(10_001);

    grpcCallDeferred.resolve(terminalResult());
    await callPromise;
  });
});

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
