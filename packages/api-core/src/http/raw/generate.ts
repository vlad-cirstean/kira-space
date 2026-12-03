import type {
  HttpBodyWire,
  HttpHeaderState,
  HttpHeaderWire,
  HttpRequestTabState,
} from '@kira/shared/domain/http';
import { goQueryEscape } from '../escape';

// The raw editor is generated for these four modes only — `formdata`/`file` have no text form that
// can be edited and parsed back (a file part is bytes on disk, not text).
const RAW_EDITABLE_BODY_MODES = ['none', 'raw', 'code', 'urlencoded'] as const;

export function canEditAsRaw(bodyMode: HttpRequestTabState['bodyMode']): boolean {
  return (RAW_EDITABLE_BODY_MODES as readonly string[]).includes(bodyMode);
}

/**
 * The active mode's text before substitution; `{{name}}` references are untouched. `urlencoded`
 * renders the encoded string, as the Go rendering and toCurl's `--data-raw` do: that is what the
 * body becomes once parsed back and sent, so the editor shows it.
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
 * Without it, a no-edit round trip through the dialog (the Content-Type to mode table has nothing
 * to map from) would apply-and-send a `code` body with `raw`'s text/plain default instead of the
 * mode's own, a wire-level change.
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
 * A stored history entry's Raw pane reader: the rendering of `generateRawRequest` over the four
 * fields a `ResponseHistorySnapshot.request` carries (method, url, headers, body). An adapter, not
 * a second generator: the stored request is already the "as sent" projection (enabled, named rows
 * only), so it needs none of the filtering `generateRawRequest`'s loop does.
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
 * `bodyTextFor`'s switch over the wire's `HttpBodyWire` shape (`mode`/`raw`/`urlEncoded`) instead
 * of the builder's `bodyMode`/`body`/`urlEncoded`: the same four editable modes; `formdata` and
 * `file` never occur since a stored request is one of the other four or empty.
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
