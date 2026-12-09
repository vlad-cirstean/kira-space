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
import { effectiveForSend } from '../../api/state/effectiveForSend';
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

// Five-mode fields onto the wire union; only the active mode's fields and enabled, named rows
// cross.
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

/**
 * Resolves non-secret {{name}} references; secrets stay 'deferred'. `dynamic` generates values for
 * send() only; the live chip never supplies it.
 */
export function resolveTabState(
  state: HttpRequestTabState,
  values: Readonly<Record<string, string>>,
  secretNames: readonly string[],
  dynamic?: (name: string) => string | null,
): ResolvedRequest {
  // URL has query-string delimiters: a terminal unresolved reference must inject no raw space, &, #
  // or =; 'deferred' secrets stay untouched.
  const { sub, subUrl, refs } = createSubstituter(values, secretNames, dynamic);

  const url = subUrl(state.url);
  const headers = resolvePairs(state.headers, sub);
  const body = substituteBody(buildBodyWire(state), sub);

  return { url, headers, body, refs };
}

// Runtime-only, never persisted: a restored tab starts with an empty response pane.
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

// Drops null (inherit) leaves so Go sees only overrides; all-inherit sends `{}`.
function buildSettingsWire(s: HttpRequestSettingsState): HttpRequestSettingsWire {
  const out: HttpRequestSettingsWire = {};
  for (const [k, v] of Object.entries(s)) {
    if (v !== null) (out as Record<string, unknown>)[k] = v;
  }
  return out;
}

export const useHttpRequestViewStore = defineStore('httpRequestView', () => {
  // Close cancels an in-flight send, which otherwise records history for a gone tab.
  const { runtime, ensureRuntime } = createRuntimeStore<HttpRequestViewRuntime>(defaultRuntime, {
    onClose: (_tabId, rt) => stopOp(rt),
  });

  /**
   * One Send op via HttpService.Send, mirroring console run(); no applyLoadFailure, since an HTTP
   * failure never touches `hydrated`. Stage 1 resolves non-secret references.
   */
  async function send(tabId: string): Promise<void> {
    const tab = findHttpRequestTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    if (rt.status === 'running') return;

    const opId = beginRequest(rt);

    try {
      // effectiveForSend awaits cache-first queries; refetches only after a broadcast invalidation.
      const { collectionId, environmentId, values, secretNames } = await effectiveForSend(
        tabId,
        tab.state.itemId,
      );
      // No {{$...}} reference means no await and no generators chunk fetch.
      const resolved = await resolveWithDynamic((dynamic) =>
        resolveTabState(tab.state, values, secretNames, dynamic),
      );
      // Tab closed or Stop pressed in pre-flight: Go never saw this op, so never send it.
      if (!findHttpRequestTab(tabId) || rt.opId !== opId) return;
      rt.preflight = false;

      // A name no variable defines blocks the send, with Go's HttpService.Send text.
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
        // The tab already knows it: '' for a scratch tab.
        itemId: tab.state.itemId ?? '',
        incognito: useTabIncognitoStore().isIncognito(tabId),
        options: buildSettingsWire(tab.state.settings),
      });
      // `rt` is captured; cleanup deletes `runtime[tabId]`, so an opId check alone passed for a
      // gone tab and recreated uncleaned history state.
      if (!findHttpRequestTab(tabId)) return;
      if (rt.opId !== opId) return; // superseded by a newer send
      rt.status = 'idle';
      rt.opId = null;
      rt.response = response;
      // Refetch the History list when showing, else mark it stale: no IPC for users who never open
      // the pane.
      useHttpHistoryStore().noteSendRecorded(tabId);
    } catch (err) {
      if (!findHttpRequestTab(tabId)) return; // same guard, failure path
      if (rt.opId !== opId) return;
      const failure = settleRequestFailure(rt, err);
      if (!failure) return;
      // Httpclient error codes never hit DISCONNECTED_CODES; a connectionless tab has no Reconnect
      // gate, so skip applyLoadFailure/unmarkHydrated.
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

// Frozen resolution for the *Copy as curl* dialog, computed once on open: re-running would re-roll
// every {{$…}}.
export interface ExportResolution {
  method: HttpMethod;
  resolved: ResolvedRequest;
  /** Every secret name stage 1 deferred, in first-seen order, for the dialog's reveal loop. */
  deferredNames: string[];
}

export async function resolveForExport(tabId: string): Promise<ExportResolution | null> {
  const tab = findHttpRequestTab(tabId);
  if (!tab) return null;

  const { values, secretNames } = await effectiveForSend(tabId, tab.state.itemId);
  const resolved = await resolveWithDynamic((dynamic) =>
    resolveTabState(tab.state, values, secretNames, dynamic),
  );

  const deferredNames: string[] = [];
  for (const ref of resolved.refs) {
    if (ref.kind === 'deferred' && !deferredNames.includes(ref.name)) deferredNames.push(ref.name);
  }

  return { method: tab.state.method, resolved, deferredNames };
}
