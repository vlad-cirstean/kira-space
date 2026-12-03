import type { HttpBodyWire } from '@kira/shared/domain/http';
import { type Reference, resolve } from './substitute';

// Behaviour is byte-identical: state.ts's own tests/ui specs pass unedited.

/** Every substitutable field, and only those — a form-data file row's `path` and the `file`
 *  body's own path are deliberately excluded (a local path is `os.Stat`-checked at send and was
 *  never seen by any picker if it came from a substituted `{{var}}`, so its failure would name a
 *  string the user never typed). */
export function substituteBody(body: HttpBodyWire, sub: (text: string) => string): HttpBodyWire {
  switch (body.mode) {
    case 'raw':
      return { ...body, raw: sub(body.raw) };
    case 'code':
      return { ...body, code: sub(body.code) };
    case 'urlencoded':
      return {
        ...body,
        urlEncoded: body.urlEncoded.map((f) => ({ name: sub(f.name), value: sub(f.value) })),
      };
    case 'formdata':
      return {
        ...body,
        formData: body.formData.map((f) => ({
          ...f,
          name: sub(f.name),
          contentType: sub(f.contentType),
          value: f.kind === 'text' ? sub(f.value) : f.value,
        })),
      };
    default:
      return body;
  }
}

export interface ResolvedRequest {
  url: string;
  headers: { name: string; value: string }[];
  body: HttpBodyWire;
  /** Every reference stage 1 found, across every D7 field — resolved, deferred (a secret, left
   *  for Go), dynamic ($-prefixed, P6), or unknown. */
  refs: Reference[];
}

/**
 * The renderer's own "stage 2" — the twin of `internal/apivars.ResolveRequest`'s own second pass,
 * over an already-resolved request rather than raw tab state.
 */
export function applySecretValues(
  resolved: ResolvedRequest,
  secretValues: Readonly<Record<string, string>>,
): ResolvedRequest {
  const sub = (text: string): string => resolve(text, secretValues, []).text;
  return {
    url: sub(resolved.url),
    headers: resolved.headers.map((h) => ({ name: sub(h.name), value: sub(h.value) })),
    body: substituteBody(resolved.body, sub),
    refs: resolved.refs,
  };
}
