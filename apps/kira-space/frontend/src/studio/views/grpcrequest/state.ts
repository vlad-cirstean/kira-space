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
import { effectiveForSend } from '../../api/state/effectiveForSend';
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

// The live view's ceiling: an infinite stream must not grow the renderer unbounded. Oldest messages
// drop; trueMessageCount keeps the real total.
const MAX_LIVE_MESSAGES = 10_000;
// Every push over the cap trims to exactly MAX_LIVE_MESSAGES: grpc-request.spec.ts asserts the
// count right after one batch crosses the ceiling.

// The response is runtime-only, never persisted.
interface GrpcRequestViewRuntime extends RequestViewRuntime {
  /**
   * The streaming subscriber's key, set with `opId` at call start but not cleared early. Events and
   * the CallResult arrive unordered: if the response lands first, the return path clears `opId`
   * before the terminal event (up to 64 trailing messages plus status) arrives. `lastCallId`
   * changes only on a new call, so matching on it is right either way.
   */
  lastCallId: string | null;
  /**
   * The callId `noteGrpcCallRecorded` already fired for: a streaming call's return and terminal
   * event both see "finished", and recording twice looped history's `load()`.
   */
  notifiedCallId: string | null;
  streaming: boolean;
  result: GrpcCallResultWire | null;
  messages: GrpcMessageWire[];
  /**
   * Every message this call has produced, kept incrementally (messages.length is capped) for the
   * "most recent 10,000 of N" sentence.
   */
  trueMessageCount: number;
  /**
   * Running total of wireBytes, updated per push rather than re-reduced on every read: O(1) per
   * message.
   */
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

// Per-call apply step: the subscription callback only finds the tab and delegates. `rt` is the
// reactive runtime the caller found.
function applyGrpcEvent(tabId: string, rt: GrpcRequestViewRuntime, event: GrpcCallEvent): void {
  // markRaw each message before it touches the reactive array: a GrpcMessageWire is immutable, so
  // Vue need not deep-proxy it.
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
    // Dedupe against call()'s return-path notify (`notifiedCallId`): whichever observes completion
    // first wins.
    if (rt.notifiedCallId !== event.callId) {
      rt.notifiedCallId = event.callId;
      useGrpcCallHistoryStore().noteGrpcCallRecorded(tabId);
    }
  }
}

export const useGrpcRequestViewStore = defineStore('grpcRequestView', () => {
  // dropResources is noDrop: the runtime lives here, so a still-running call is cancelled through
  // this hook.
  const { runtime, ensureRuntime } = createRuntimeStore<GrpcRequestViewRuntime>(defaultRuntime, {
    onClose: (_tabId, rt) => stopOp(rt),
  });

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

  /**
   * One Call op via GrpcService.Call and the op scheduler, unary or streaming; `streaming` comes
   * from the resolved method.
   */
  async function call(tabId: string): Promise<void> {
    const tab = findGrpcRequestTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    if (rt.status === 'running') return;
    ensureGrpcCallSubscription();

    const schema =
      queryClient.getQueryData<GrpcSchemaWire>(grpcSchemaKey(grpcSchemaSourceFor(tab))) ?? null;
    const method = findMethod(schema, tab.state.service, tab.state.method);
    // `streaming` must not default to false while the schema is unloaded: a streaming method went
    // out as unary. Enter and the palette bypass the disabled Call button.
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
      const { collectionId, environmentId, values, secretNames } = await effectiveForSend(
        tabId,
        tab.state.itemId,
      );
      const resolved = await resolveWithDynamic((dynamic) =>
        resolveGrpcTabState(tab.state, values, secretNames, dynamic),
      );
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
      // Dedupe against applyGrpcEvent's terminal-event notify (`notifiedCallId`): the terminal
      // event may already have recorded this callId.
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
