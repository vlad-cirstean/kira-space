import type { HttpSavedRequest } from '@kira/shared/domain/collections';
import { HTTP_METHODS, type HttpMethod, type HttpRequestTabState } from '@kira/shared/domain/http';

// Two views of one request exist by construction: api_items.request_json (the saved one) and
// tabs.state_json (the tab's, autosaved on the 1 s debounce). They are not merged:
//
//   - Autosaving edits into the collection row would make "open a saved request and try
//     something", the most common action, destructive, and leave nowhere to stand for a Revert.
//   - A stored dirty flag is declined. Dirtiness is toSavedRequest(state) compared against the
//     saved document, a pure function of two things in memory, so no flag can be set, cleared,
//     migrated or wrong.
//
// Pure and DOM-free, like url.ts.

/**
 * The request half of the tab's state. Dropping the four UI-only fields (requestPane, responsePane,
 * responseView, requestPaneHeight) plus itemId/name keeps resizing the request pane from marking a
 * request dirty.
 */
export function toSavedRequest(state: HttpRequestTabState): HttpSavedRequest {
  return {
    method: state.method,
    url: state.url,
    headers: state.headers.map((h) => ({ ...h })),
    bodyMode: state.bodyMode,
    body: state.body,
    code: state.code,
    codeLanguage: state.codeLanguage,
    urlEncoded: state.urlEncoded.map((f) => ({ ...f })),
    formData: state.formData.map((f) => ({ ...f })),
    binaryFile: state.binaryFile ? { ...state.binaryFile } : null,
    paramDescriptions: { ...state.paramDescriptions },
  };
}

/**
 * The same fields back, as a patch over tab state; the caller supplies itemId/name and the tab's
 * UI-only fields. Rows are copied so a stored document and a tab never share a row object (as
 * `duplicateState`'s deep copy).
 */
export function fromSavedRequest(saved: HttpSavedRequest): Partial<HttpRequestTabState> {
  return {
    method: toBuilderMethod(saved.method),
    url: saved.url,
    headers: saved.headers.map((h) => ({ ...h })),
    bodyMode: saved.bodyMode,
    body: saved.body,
    code: saved.code,
    codeLanguage: saved.codeLanguage,
    urlEncoded: saved.urlEncoded.map((f) => ({ ...f })),
    formData: saved.formData.map((f) => ({ ...f })),
    binaryFile: saved.binaryFile ? { ...saved.binaryFile } : null,
    paramDescriptions: { ...saved.paramDescriptions },
  };
}

// The original spelling stays in api_items.request_json and in origin_json, so an untouched request
// still exports as PROPFIND; widening the vocabulary is a request-builder change.
const BUILDER_METHODS = new Set<string>(HTTP_METHODS);

export function toBuilderMethod(method: string): HttpMethod {
  const upper = method.toUpperCase();
  return BUILDER_METHODS.has(upper) ? (upper as HttpMethod) : 'GET';
}

/**
 * A structural comparison of the two documents. `null` for the saved side means the tab is bound to
 * a row not read (or no longer resolving): not dirty, since there is nothing to differ from and the
 * orphan rule sends Save to Save as.
 */
export function isDirty(state: HttpRequestTabState, saved: HttpSavedRequest | null): boolean {
  if (!saved) return false;
  // The saved side is compared through the same coercion the tab was opened with, so a request
  // whose method this builder cannot show does not read as edited the instant it is opened.
  return !sameRequest(toSavedRequest(state), { ...saved, method: toBuilderMethod(saved.method) });
}

export function sameRequest(a: HttpSavedRequest, b: HttpSavedRequest): boolean {
  if (
    a.method !== b.method ||
    a.url !== b.url ||
    a.bodyMode !== b.bodyMode ||
    a.body !== b.body ||
    a.code !== b.code ||
    a.codeLanguage !== b.codeLanguage
  ) {
    return false;
  }
  if (!sameRows(a.headers, b.headers, sameNameValue)) return false;
  if (!sameRows(a.urlEncoded, b.urlEncoded, sameNameValue)) return false;
  if (!sameRows(a.formData, b.formData, sameFormField)) return false;
  if (!sameBinaryFile(a.binaryFile, b.binaryFile)) return false;
  return sameStringMap(a.paramDescriptions, b.paramDescriptions);
}

function sameRows<T>(a: readonly T[], b: readonly T[], eq: (x: T, y: T) => boolean): boolean {
  return a.length === b.length && a.every((row, i) => eq(row, b[i]));
}

// ParamDescriptions' own comparison — key order is exactly the "not guaranteed across
// two objects built by different code paths" case this file's own top comment already names.
function sameStringMap(a: Record<string, string>, b: Record<string, string>): boolean {
  const aKeys = Object.keys(a);
  if (aKeys.length !== Object.keys(b).length) return false;
  return aKeys.every((k) => a[k] === b[k]);
}

function sameNameValue(
  a: { name: string; value: string; enabled: boolean; description: string },
  b: { name: string; value: string; enabled: boolean; description: string },
): boolean {
  return (
    a.name === b.name &&
    a.value === b.value &&
    a.enabled === b.enabled &&
    a.description === b.description
  );
}

function sameFormField(
  a: HttpSavedRequest['formData'][number],
  b: HttpSavedRequest['formData'][number],
): boolean {
  return (
    a.name === b.name &&
    a.kind === b.kind &&
    a.value === b.value &&
    a.path === b.path &&
    a.contentType === b.contentType &&
    a.enabled === b.enabled &&
    a.description === b.description
  );
}

// fileName/fileSize are display conveniences derived from the path, so re-picking the same file
// must not read as an edit — the same members internal/postman's own comparison leaves out.
function sameBinaryFile(
  a: HttpSavedRequest['binaryFile'],
  b: HttpSavedRequest['binaryFile'],
): boolean {
  if (a === null || b === null) return a === b;
  return a.path === b.path;
}
