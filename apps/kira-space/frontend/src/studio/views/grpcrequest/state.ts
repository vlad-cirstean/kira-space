import type {
  GrpcCallEvent,
  GrpcCallResultWire,
  GrpcMessageWire,
  GrpcSchemaWire,
} from '@shared/domain/grpc';
import { t } from '@theme/i18n';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { markRaw } from 'vue';
import { variablesForSend } from '../../api/state/variables';
import { findGrpcRequestTab } from '../../api/tabs';
import { control } from '../../bridge/control';
import { useTabIncognitoStore } from '../../state/tabIncognito';
import {
  beginRequest,
  createRequestFieldFilter,
  defaultRequestRuntime,
  type RequestViewRuntime,
  settleRequestFailure,
  stopRequest,
} from '../shared/request/requestOp';
import { resolveWithDynamic } from '../shared/request/resolve';
import { createRuntimeStore, stopOp } from '../shared/viewOp';
import { useGrpcCallHistoryStore } from './history';
import { resolveGrpcTabState } from './resolve';
import { grpcSchemaKey, grpcSchemaSourceFor } from './schemaQuery';

// The live view's own ceiling — an infinite stream must not grow the renderer without bound.
// The oldest messages are dropped once this is exceeded; trueMessageCount (below) keeps the real
// total so D17's "showing the most recent 10,000 of N" sentence can still name it.
const MAX_LIVE_MESSAGES = 10_000;
// Trimming to 90% of the cap (to amortize the splice) was reverted: the live view keeps exactly the
// most recent MAX_LIVE_MESSAGES, and grpc-request.spec.ts's "caps at 10,000 and shows the true
// total" asserts that count right after one batch crosses the ceiling. Every push over the cap trims
// to exactly MAX_LIVE_MESSAGES.

// The response is runtime-only, never persisted.
interface GrpcRequestViewRuntime extends RequestViewRuntime {
  /** The streaming event subscriber's key, set with `opId` when a call starts and not cleared early
   *  like `opId`. Messages arrive on the event channel while the CallResult returns on the control
   *  plane, unordered. If the response lands first, the return path clears `opId` before the
   *  terminal event (up to grpcCoalesceMaxBatch (64) trailing messages plus the terminal status) is
   *  delivered, and matching against `opId` would drop it. `lastCallId` changes only on a new call,
   *  so matching on it is correct whichever side finishes first. */
  lastCallId: string | null;
  /** The callId `noteGrpcCallRecorded` already fired for. For a server-streaming call both the
   *  control-plane return and the terminal event (`applyGrpcEvent`'s `done` branch) see "finished",
   *  whichever lands first; calling it from both recorded the call twice and fed history's `load()`
   *  two overlapping refreshes that retry-looped forever. Recording once per callId; unary
   *  (no streaming events) still records once, from the return path. */
  notifiedCallId: string | null;
  streaming: boolean;
  result: GrpcCallResultWire | null;
  /** Capped at MAX_LIVE_MESSAGES — the oldest are spliced off the head as new ones arrive. */
  messages: GrpcMessageWire[];
  /** The true count of every message this call has produced so far — kept incrementally
   *  (never re-derived from messages.length, which is capped) so D17's "showing the most recent
   *  10,000 of N" sentence can name the real N once messages.length has hit the ceiling. */
  trueMessageCount: number;
  /** Running total of wireBytes across every message received so far, updated once per push
   *  rather than re-`reduce`d over `messages` on every read — the same reasoning as
   *  trueMessageCount, and what makes the response pane's own byte total O(1) per message instead
   *  of O(N) per push. */
  messageBytes: number;
  schemaFilter: string;
}

function defaultRuntime(): GrpcRequestViewRuntime {
  return {
    ...defaultRequestRuntime(),
    lastCallId: null,
    notifiedCallId: null,
    streaming: false,
    result: null,
    messages: [],
    trueMessageCount: 0,
    messageBytes: 0,
    schemaFilter: '',
  };
}

/** Finds one method in a loaded schema by "Service/Method" full name. */
export function findMethod(
  schema: GrpcSchemaWire | null,
  service: string,
  method: string,
): { clientStreaming: boolean; serverStreaming: boolean; requestTemplate: string } | null {
  if (!schema) return null;
  const svc = schema.services.find((s) => s.fullName === service);
  const m = svc?.methods.find((m) => m.name === method);
  return m ?? null;
}

// The event handler's per-call apply step, so ensureGrpcCallSubscription's callback only finds the
// matching tab and delegates. `rt` is the reactive runtime the caller found; a plain event handler
// has no active effect to preserve, so writing here carries no dependency-tracking risk.
function applyGrpcEvent(tabId: string, rt: GrpcRequestViewRuntime, event: GrpcCallEvent): void {
  // markRaw each incoming message before it touches the reactive rt.messages array: a
  // GrpcMessageWire is immutable (never mutated in place), so Vue need not deep-proxy it.
  rt.messages.push(...event.messages.map((m) => markRaw(m)));
  rt.trueMessageCount += event.messages.length;
  for (const m of event.messages) rt.messageBytes += m.wireBytes;
  if (rt.messages.length > MAX_LIVE_MESSAGES) {
    rt.messages.splice(0, rt.messages.length - MAX_LIVE_MESSAGES);
  }
  if (event.done) {
    rt.opId = null;
    if (event.error) {
      rt.status = event.error.code === 'E_CANCELLED' ? 'cancelled' : 'error';
      rt.error = event.error;
      if (event.status) rt.result = event.status;
    } else {
      rt.status = 'idle';
      rt.result = event.status ?? rt.result;
    }
    // P108 F1: dedupe against call()'s own return-path notify (see `notifiedCallId` doc) —
    // whichever of the two observes this call's completion first wins.
    if (rt.notifiedCallId !== event.callId) {
      rt.notifiedCallId = event.callId;
      useGrpcCallHistoryStore().noteGrpcCallRecorded(tabId);
    }
  }
}

export const useGrpcRequestViewStore = defineStore('grpcRequestView', () => {
  // dropResources is noDrop (the registry entry) — the runtime lives here, and a still-running
  // call must be cancelled through this hook rather than through dropResources.
  const { runtime, ensureRuntime } = createRuntimeStore<GrpcRequestViewRuntime>(defaultRuntime, {
    onClose: (_tabId, rt) => stopOp(rt),
  });

  // ---- D7/D8: the call itself ----

  let subscribedToGrpcCall = false;
  function ensureGrpcCallSubscription(): void {
    if (subscribedToGrpcCall) return;
    subscribedToGrpcCall = true;
    control.onGrpcCall((event) => {
      for (const tabId of Object.keys(runtime)) {
        const rt = runtime[tabId];
        if (!rt || rt.lastCallId !== event.callId) continue;
        applyGrpcEvent(tabId, rt, event);
        break;
      }
    });
  }

  /** One Call op, run through GrpcService.Call → the existing op scheduler. Unary and
   *  server-streaming both go through this one function — Go is told which (`streaming`) from the
   *  method the schema already resolved. */
  async function call(tabId: string): Promise<void> {
    const tab = findGrpcRequestTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    if (rt.status === 'running') return;
    ensureGrpcCallSubscription();

    const schema =
      queryClient.getQueryData<GrpcSchemaWire>(grpcSchemaKey(grpcSchemaSourceFor(tab))) ?? null;
    const method = findMethod(schema, tab.state.service, tab.state.method);
    // `streaming` must not default to false when the schema is not loaded (a Call right after
    // mount or a method switch): a server-streaming method went out as a unary call, silently wrong.
    // GrpcRequestView.vue's Call button disables until findMethod resolves, but Enter and the
    // command palette reach this directly, so the real guard is here: bail with a clear error.
    if (!method) {
      rt.status = 'error';
      rt.error = {
        code: 'client',
        message: t('studio.grpc.call.methodUnresolved.error'),
      };
      return;
    }
    const streaming = method.serverStreaming;

    const opId = beginRequest(rt);
    rt.lastCallId = opId;
    rt.result = null;
    rt.messages = [];
    rt.trueMessageCount = 0;
    rt.messageBytes = 0;
    rt.streaming = streaming;

    try {
      const { collectionId, environmentId, values, secretNames } = await variablesForSend(
        tabId,
        tab.state.itemId,
      );
      const resolved = await resolveWithDynamic((dynamic) =>
        resolveGrpcTabState(tab.state, values, secretNames, dynamic),
      );
      // Tab closed or Stop pressed during pre-flight: Go never saw this op, so never call it.
      if (!findGrpcRequestTab(tabId) || rt.opId !== opId) return;
      rt.preflight = false;

      const result = await control.grpcCall({
        opId,
        tabId,
        streaming,
        descriptorMode: tab.state.descriptorMode,
        target: resolved.target,
        tls: {
          enabled: tab.state.tlsMode === 'tls',
          caFile: tab.state.caFile,
          serverName: tab.state.serverName,
        },
        protoPath: tab.state.protoPath,
        importPaths: tab.state.importPaths,
        service: tab.state.service,
        method: tab.state.method,
        messageJson: resolved.message,
        metadata: resolved.metadata,
        collectionId,
        environmentId,
        itemId: tab.state.itemId ?? '',
        incognito: useTabIncognitoStore().isIncognito(tabId),
      });
      if (rt.opId !== opId) return; // superseded, or the streaming subscription already finished it
      rt.status = 'idle';
      rt.opId = null;
      rt.result = result;
      if (!streaming && result.messages) {
        rt.messages = result.messages;
        rt.trueMessageCount = result.messages.length;
        rt.messageBytes = result.messages.reduce((n, m) => n + m.wireBytes, 0);
      }
      // P108 F1: dedupe against applyGrpcEvent's own terminal-event notify (see `notifiedCallId`
      // doc) — for a streaming call the terminal event may already have recorded this callId.
      if (rt.notifiedCallId !== opId) {
        rt.notifiedCallId = opId;
        useGrpcCallHistoryStore().noteGrpcCallRecorded(tabId);
      }
    } catch (err) {
      if (!findGrpcRequestTab(tabId) || rt.opId !== opId) return;
      const failure = settleRequestFailure(rt, err);
      if (!failure) return;
      rt.error = { code: failure.code, message: failure.message };
    }
  }

  const stop = (tabId: string): void => stopRequest(runtime[tabId]);

  const { setFieldFilter, setFieldFilterQuery } = createRequestFieldFilter(ensureRuntime);

  function setSchemaFilter(tabId: string, query: string): void {
    ensureRuntime(tabId).schemaFilter = query;
  }

  return { runtime, call, stop, setFieldFilter, setFieldFilterQuery, setSchemaFilter };
});
