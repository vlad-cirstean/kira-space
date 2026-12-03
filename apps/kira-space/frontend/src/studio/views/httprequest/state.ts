import { type ResolvedRequest, substituteBody } from '@kira/api-core';
import type {
  HttpBodyWire,
  HttpMethod,
  HttpRequestSettingsState,
  HttpRequestSettingsWire,
  HttpRequestTabState,
  HttpResponseWire,
} from '@shared/domain/http';
import { t } from '@theme/i18n';
import { defineStore } from 'pinia';
import { variablesForSend } from '../../api/state/variables';
import { findHttpRequestTab } from '../../api/tabs';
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
import { createSubstituter, resolvePairs, resolveWithDynamic } from '../shared/request/resolve';
import { unresolvedOf } from '../shared/request/unresolved';
import { createRuntimeStore, stopOp } from '../shared/viewOp';
import { useHttpHistoryStore } from './history';

export type { ResolvedRequest } from '@kira/api-core';

// The state's five-mode fields translated onto the wire union. Only the active mode's serializer fields are populated (Go's buildBody() switches on `Body.Mode`). Only enabled, named rows cross the wire.
function buildBodyWire(state: HttpRequestTabState): HttpBodyWire {
  const empty: HttpBodyWire = {
    mode: 'none',
    raw: '',
    code: '',
    codeLanguage: '',
    urlEncoded: [],
    formData: [],
    file: '',
  };
  switch (state.bodyMode) {
    case 'none':
      return empty;
    case 'raw':
      return { ...empty, mode: 'raw', raw: state.body };
    case 'code':
      return { ...empty, mode: 'code', codeLanguage: state.codeLanguage, code: state.code };
    case 'urlencoded':
      return {
        ...empty,
        mode: 'urlencoded',
        urlEncoded: state.urlEncoded
          .filter((f) => f.enabled && f.name.trim() !== '')
          .map((f) => ({ name: f.name, value: f.value })),
      };
    case 'formdata':
      return {
        ...empty,
        mode: 'formdata',
        formData: state.formData
          .filter((f) => f.enabled && f.name.trim() !== '')
          .map((f) => ({
            name: f.name,
            kind: f.kind,
            value: f.value,
            path: f.path,
            contentType: f.contentType,
          })),
      };
    case 'file':
      return { ...empty, mode: 'file', file: state.binaryFile?.path ?? '' };
  }
}

/** Resolves every non-secret {{name}} reference across the URL, enabled headers and the active body mode's fields; a secret name stays verbatim and is classified 'deferred' (Go finishes it, after op.SetCommand).
 * Pure: called by send() and by HttpRequestView.vue's live "unresolved reference" chip. `dynamic` is send()'s {{$name}} generator callback, forwarded to every `resolve()`; the live preview never supplies it: the chip must never generate a value. */
export function resolveTabState(
  state: HttpRequestTabState,
  values: Readonly<Record<string, string>>,
  secretNames: readonly string[],
  dynamic?: (name: string) => string | null,
): ResolvedRequest {
  // The URL is the one field with query-string delimiter syntax to break: a terminal unresolved reference (a typo, an uncatalogued {{$generator}}) must not inject a raw space/&/#/=.
  // A 'deferred' secret is unaffected: sanitizeUrlSpan never touches it, so Go's apivars.Resolve still finds it.
  const { sub, subUrl, refs } = createSubstituter(values, secretNames, dynamic);

  const url = subUrl(state.url);
  const headers = resolvePairs(state.headers, sub);
  const body = substituteBody(buildBodyWire(state), sub);

  return { url, headers, body, refs };
}

// The response is runtime-only, never persisted: a restored tab's response pane starts empty.
interface HttpRequestViewRuntime extends RequestViewRuntime {
  error: { code: string; message: string } | null;
  response: HttpResponseWire | null;
  headerFilter: string;
}

function defaultRuntime(): HttpRequestViewRuntime {
  return {
    ...defaultRequestRuntime(),
    response: null,
    headerFilter: '',
  };
}

// Drops every null (inherit) leaf, so Go's Options sees only what this request overrides and an all-inherit request sends `{}`.
function buildSettingsWire(s: HttpRequestSettingsState): HttpRequestSettingsWire {
  const out: HttpRequestSettingsWire = {};
  for (const [k, v] of Object.entries(s)) {
    if (v !== null) (out as Record<string, unknown>)[k] = v;
  }
  return out;
}

export const useHttpRequestViewStore = defineStore('httpRequestView', () => {
  // Close cancels an in-flight send: it otherwise kept running in Go and recording history for a
  // tab already gone.
  const { runtime, ensureRuntime } = createRuntimeStore<HttpRequestViewRuntime>(defaultRuntime, {
    onClose: (_tabId, rt) => stopOp(rt),
  });

  /** One Send op via HttpService.Send and the op scheduler; mirrors console/state.ts's run() (manual status/opId preamble, no beginOp/applyLoadFailure: an HTTP failure never touches tabsState.hydrated, there is no connection to reconnect).
   * Stage 1 resolves every non-secret reference before the wire args are built; collectionId/environmentId travel so Go's stage 2 can finish the rest. */
  async function send(tabId: string): Promise<void> {
    const tab = findHttpRequestTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    if (rt.status === 'running') return;

    const opId = beginRequest(rt);

    try {
      // variablesForSend awaits the tree/environments/variable-row queries (cache-first; refetches only when a broadcast invalidated them).
      const { collectionId, environmentId, values, secretNames } = await variablesForSend(
        tabId,
        tab.state.itemId,
      );
      // No {{$...}} reference means no await and no dynamic-generators chunk fetch.
      const resolved = await resolveWithDynamic((dynamic) =>
        resolveTabState(tab.state, values, secretNames, dynamic),
      );
      // Tab closed or Stop pressed during pre-flight: Go never saw this op, so never send it.
      if (!findHttpRequestTab(tabId) || rt.opId !== opId) return;
      rt.preflight = false;

      // A name no variable defines blocks the send, with the same text as Go's HttpService.Send.
      const unresolved = unresolvedOf(resolved.refs);
      if (unresolved.length > 0) {
        rt.opId = null;
        rt.status = 'error';
        rt.response = null;
        rt.error = {
          code: 'E_BAD_REQUEST',
          message: t('backend.studio.http.unresolvedVariables.body', {
            names: unresolved.map((r) => r.name).join(', '),
          }),
        };
        return;
      }

      const response = await control.httpSend({
        opId,
        tabId,
        method: tab.state.method,
        url: resolved.url,
        headers: resolved.headers,
        body: resolved.body,
        collectionId,
        environmentId,
        // The tab already knows it: '' for a scratch tab, like collectionId's "possibly empty" shape above.
        itemId: tab.state.itemId ?? '',
        incognito: useTabIncognitoStore().isIncognito(tabId),
        options: buildSettingsWire(tab.state.settings),
      });
      // `rt` is a captured reference to the possibly cleaned-up runtime: closing the tab mid-send never touched `rt.opId` (cleanup stops the op and deletes `runtime[tabId]`),
      // so the opId check alone passed for a gone tab and noteSendRecorded recreated a history runtime and seq entry nothing ever cleans up.
      if (!findHttpRequestTab(tabId)) return;
      if (rt.opId !== opId) return; // superseded by a newer send
      rt.status = 'idle';
      rt.opId = null;
      rt.response = response;
      // Refetches the History pane's list when it is showing, otherwise just marks it stale: a user who never opens the pane pays no IPC per send.
      useHttpHistoryStore().noteSendRecorded(tabId);
    } catch (err) {
      if (!findHttpRequestTab(tabId)) return; // same guard, failure path
      if (rt.opId !== opId) return;
      const failure = settleRequestFailure(rt, err);
      if (!failure) return;
      // Httpclient's error codes never land in viewOp.ts's DISCONNECTED_CODES, so this is never 'disconnected'; applyLoadFailure/unmarkHydrated are deliberately not called:
      // a connectionless tab has nothing for a Reconnect gate to gate.
      rt.response = null;
      rt.error = { code: failure.code, message: failure.message };
    }
  }

  const stop = (tabId: string): void => stopRequest(runtime[tabId]);

  const { setFieldFilter, setFieldFilterQuery } = createRequestFieldFilter(ensureRuntime);

  function setHeaderFilter(tabId: string, query: string): void {
    ensureRuntime(tabId).headerFilter = query;
  }

  return {
    runtime,
    send,
    stop,
    setFieldFilter,
    setFieldFilterQuery,
    setHeaderFilter,
  };
});

// The *Copy as curl* dialog's frozen resolution, computed once on open (as send() does: only a request referencing a dynamic value pays for loadDynamicGenerator()'s chunk). http/state/curl.ts cannot import views/**.
// Called once, not per render: re-running would re-roll every {{$…}} the dialog shows.
export interface ExportResolution {
  method: HttpMethod;
  resolved: ResolvedRequest;
  /** Every distinct secret name stage 1 deferred, in first-encountered order: what the dialog's reveal loop walks. */
  deferredNames: string[];
}

export async function resolveForExport(tabId: string): Promise<ExportResolution | null> {
  const tab = findHttpRequestTab(tabId);
  if (!tab) return null;

  const { values, secretNames } = await variablesForSend(tabId, tab.state.itemId);
  const resolved = await resolveWithDynamic((dynamic) =>
    resolveTabState(tab.state, values, secretNames, dynamic),
  );

  const deferredNames: string[] = [];
  for (const ref of resolved.refs) {
    if (ref.kind === 'deferred' && !deferredNames.includes(ref.name)) deferredNames.push(ref.name);
  }

  return { method: tab.state.method, resolved, deferredNames };
}
