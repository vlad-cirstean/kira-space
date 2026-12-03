// URLSearchParams.toString() encodes a space as '+', so a round trip through the Params table would
// rewrite a user's %20; these functions never do.

import { t } from '@theme/i18n';
import { splitTemplateSpans } from './substitute';

export interface SplitUrl {
  base: string;
  /** Without the leading '?'. */
  query: string;
  /** Without the leading '#'. */
  hash: string;
}

/** Two indexOfs, not new URL() — a half-typed URL ('api.exa') must still split cleanly. */
export function splitUrl(text: string): SplitUrl {
  const hashIdx = text.indexOf('#');
  const beforeHash = hashIdx >= 0 ? text.slice(0, hashIdx) : text;
  const hash = hashIdx >= 0 ? text.slice(hashIdx + 1) : '';
  const queryIdx = beforeHash.indexOf('?');
  const base = queryIdx >= 0 ? beforeHash.slice(0, queryIdx) : beforeHash;
  const query = queryIdx >= 0 ? beforeHash.slice(queryIdx + 1) : '';
  return { base, query, hash };
}

export interface QueryPair {
  name: string;
  value: string;
  /**
   * True when the pair's text had no `=` (a bare `?flag`, not `?flag=`). buildQuery rebuilds it as
   * `flag`; without it any other row's edit turned a valueless flag into `flag=`, a different
   * request for a server that tells them apart. Optional: new rows are never bare; a non-empty
   * `value` is never bare.
   */
  bare?: boolean;
}

// Adopting `+`-means-space is rejected for the same reason the header rejects it for `%20`.
function decodeComponent(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    // A malformed escape (a bare '%' from mid-typing) passes through raw rather than throwing.
    return s;
  }
}

/** Split on '&', then the first '=' of each pair — `parseQuery('a=1&b') → [{a,1},{b,''}]`. */
export function parseQuery(query: string): QueryPair[] {
  if (!query) return [];
  return query
    .split('&')
    .filter((pair) => pair.length > 0)
    .map((pair) => {
      const eq = pair.indexOf('=');
      const rawName = eq >= 0 ? pair.slice(0, eq) : pair;
      const rawValue = eq >= 0 ? pair.slice(eq + 1) : '';
      return { name: decodeComponent(rawName), value: decodeComponent(rawValue), bare: eq < 0 };
    });
}

/**
 * encodeURIComponent each half, never URLSearchParams.toString() ('+' not '%20' would rewrite what
 * the user typed). A `{{name}}` reference is left unencoded, since neither substitution engine
 * (`resolve`, internal/apivars/resolve.go) recognises its encoded form.
 */
function encodeQueryComponent(s: string): string {
  return splitTemplateSpans(s)
    .map((span) =>
      span.isReference ? span.text : encodeURIComponent(span.text).replace(/%2B/g, '+'),
    )
    .join('');
}

export function buildQuery(pairs: readonly QueryPair[]): string {
  return pairs
    .map((p) =>
      p.bare && p.value === ''
        ? encodeQueryComponent(p.name)
        : `${encodeQueryComponent(p.name)}=${encodeQueryComponent(p.value)}`,
    )
    .join('&');
}

/**
 * Rebuilds the description side-car map from the rows just written, so a rename moves the
 * description and a deleted param's key is pruned. A duplicate name (`?a=1&a=2`) shares one
 * description, the last row winning (known limitation).
 */
export function reconcileParamDescriptions(
  rows: readonly { name: string; description?: string }[],
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const row of rows) {
    if (row.name && row.description) out[row.name] = row.description;
  }
  return out;
}

function withScheme(base: string): string {
  return /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(base) ? base : `https://${base}`;
}

/**
 * The URL's path, else host, else raw text, else 'New request'; a saved request's name wins, so
 * "Create order" never renders as /v2/orders.
 */
export function httpRequestTitle(state: { url: string; name?: string }): string {
  if (state.name) return state.name;
  const url = state.url.trim();
  if (!url) return t('studio.api.common.newRequest.label');
  const { base } = splitUrl(url);
  try {
    const parsed = new URL(withScheme(base));
    if (parsed.pathname.length > 1) return parsed.pathname;
    if (parsed.host) return parsed.host;
  } catch {
    // Not parseable yet (mid-typing) — fall through to the raw text.
  }
  return url;
}
