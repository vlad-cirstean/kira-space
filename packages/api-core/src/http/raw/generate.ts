import type {
  HttpBodyWire,
  HttpHeaderState,
  HttpHeaderWire,
  HttpRequestTabState,
} from '@kira/shared/domain/http';
import { goQueryEscape } from '../escape';

// Raw editor covers these four modes only: `formdata`/`file` have no editable text form.
const RAW_EDITABLE_BODY_MODES = ['none', 'raw', 'code', 'urlencoded'] as const;

export function canEditAsRaw(bodyMode: HttpRequestTabState['bodyMode']): boolean {
  return (RAW_EDITABLE_BODY_MODES as readonly string[]).includes(bodyMode);
}

/**
 * The active mode's text before substitution; `{{name}}` references stay. `urlencoded` renders the
 * encoded string, as the Go rendering and toCurl do.
 */
function bodyTextFor(state: HttpRequestTabState): string {
  switch (state.bodyMode) {
    case 'none':
      return '';
    case 'raw':
      return state.body;
    case 'code':
      return state.code;
    case 'urlencoded':
      return state.urlEncoded
        .filter((f) => f.enabled && f.name.trim() !== '')
        .map((f) => `${goQueryEscape(f.name)}=${goQueryEscape(f.value)}`)
        .join('&');
    default:
      // formdata/file — never reached (canEditAsRaw gates the caller), '' is the safe fallback.
      return '';
  }
}

/** The rows `generateRawRequest` emits; `mergeRawHeaders` reads the rest as non-emitted. */
export function isRawEmittedHeader(h: HttpHeaderState): boolean {
  return h.enabled && h.name.trim() !== '';
}

function hasUserContentType(state: HttpRequestTabState): boolean {
  return state.headers.some((h) => h.enabled && h.name.trim().toLowerCase() === 'content-type');
}

/**
 * Without it, a no-edit dialog round trip would apply a `code` body with `raw`'s text/plain
 * default, a wire-level change.
 */
export function generateRawRequest(state: HttpRequestTabState, defaultContentType: string): string {
  const lines = [`${state.method} ${state.url} HTTP/1.1`];
  for (const h of state.headers) {
    if (isRawEmittedHeader(h)) lines.push(`${h.name}: ${h.value}`);
  }
  if (state.bodyMode !== 'none' && defaultContentType && !hasUserContentType(state)) {
    lines.push(`Content-Type: ${defaultContentType}`);
  }
  const body = bodyTextFor(state);
  return `${lines.join('\n')}\n\n${body}`;
}

/**
 * Raw pane reader for a stored history entry: an adapter over `ResponseHistorySnapshot.request`,
 * already the as-sent projection, so it skips the filtering.
 */
export function generateRawRequestFromStored(
  request: { method: string; url: string; headers: HttpHeaderWire[]; body: HttpBodyWire },
  defaultContentType: string,
): string {
  const lines = [`${request.method} ${request.url} HTTP/1.1`];
  for (const h of request.headers) lines.push(`${h.name}: ${h.value}`);
  const hasContentType = request.headers.some(
    (h) => h.name.trim().toLowerCase() === 'content-type',
  );
  if (request.body.mode !== 'none' && defaultContentType && !hasContentType) {
    lines.push(`Content-Type: ${defaultContentType}`);
  }
  return `${lines.join('\n')}\n\n${storedBodyTextFor(request.body)}`;
}

/**
 * Switches over the wire's `HttpBodyWire` shape; `formdata` and `file` never occur in a stored
 * request.
 */
function storedBodyTextFor(body: HttpBodyWire): string {
  switch (body.mode) {
    case 'none':
      return '';
    case 'raw':
      return body.raw;
    case 'code':
      return body.code;
    case 'urlencoded':
      return body.urlEncoded
        .map((f) => `${goQueryEscape(f.name)}=${goQueryEscape(f.value)}`)
        .join('&');
    default:
      return '';
  }
}
