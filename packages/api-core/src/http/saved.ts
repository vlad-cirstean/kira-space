import type { HttpSavedRequest } from '@kira/shared/domain/collections';
import { HTTP_METHODS, type HttpMethod, type HttpRequestTabState } from '@kira/shared/domain/http';

// Two views of one request exist: api_items.request_json (saved) and tabs.state_json (the tab's,
// autosaved on a 1 s debounce). They are not merged:
//   - Autosaving into the collection row would make "open a saved request and try something"
//     destructive and leave no Revert.
//   - No stored dirty flag: dirtiness is toSavedRequest(state) compared with the saved document, a
//     pure function that cannot be stale.
// Pure and DOM-free, like url.ts.

/**
 * The request half of tab state; dropping the four UI-only fields plus itemId/name keeps resizing a
 * pane from marking a request dirty.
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
 * The fields back as a patch over tab state; the caller supplies itemId/name and UI-only fields.
 * Rows are copied so a stored document and a tab never share a row object.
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

// The original spelling stays in api_items.request_json and origin_json, so an untouched request
// still exports as PROPFIND; widening the vocabulary is a request-builder change.
const BUILDER_METHODS = new Set<string>(HTTP_METHODS);

export function toBuilderMethod(method: string): HttpMethod {
  const upper = method.toUpperCase();
  return BUILDER_METHODS.has(upper) ? (upper as HttpMethod) : 'GET';
}

/**
 * A structural comparison; a `null` saved side (row unread or no longer resolving) is not dirty,
 * since the orphan rule sends Save to Save as.
 */
export function isDirty(state: HttpRequestTabState, saved: HttpSavedRequest | null): boolean {
  if (!saved) return false;
  // The saved side goes through the coercion the tab opened with, so an unsupported method does not
  // read as edited on open.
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

// Key order is the "not guaranteed across code paths" case this file's top comment names.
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

// fileName and fileSize derive from the path, so re-picking the same file must not read as an edit
// (as internal/postman's comparison).
function sameBinaryFile(
  a: HttpSavedRequest['binaryFile'],
  b: HttpSavedRequest['binaryFile'],
): boolean {
  if (a === null || b === null) return a === b;
  return a.path === b.path;
}
