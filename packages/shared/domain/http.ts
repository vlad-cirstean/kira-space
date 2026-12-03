import { type MessageKey, t } from '@theme/i18n';
import { z } from 'zod';

import { type HttpVersion, httpVersionSchema } from './settings';

// Wire shapes live in Go (`internal/httpclient`) and are mirrored here, not re-validated: `control.ts`'s
// `httpSend` `trust<T>()`s the bound call's result. These types give the renderer something to type
// against, not a guard on input Go already produced.

export const HTTP_METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'] as const;
export const httpMethodSchema = /*#__PURE__*/ z.enum(HTTP_METHODS);
export type HttpMethod = z.infer<typeof httpMethodSchema>;

export interface HttpHeaderWire {
  name: string;
  value: string;
}

export interface HttpRedirectHop {
  status: number;
  url: string;
}

// The wire's body mode spelling (httpclient.BodyMode). Distinct from the state schema's
// `httpBodyModeSchema` (same five values): the wire never carries the legacy 'json' alias; state.ts's
// send() resolves it first.
export type HttpBodyModeWire = 'none' | 'raw' | 'code' | 'urlencoded' | 'formdata' | 'file';

// httpclient.Field — one urlencoded row.
export interface HttpFieldWire {
  name: string;
  value: string;
}

// httpclient.FormField — one form-data row. `kind === 'file'` means `path` is an absolute local
// path and `value` is ignored (D4: a file's bytes never cross this bridge, only its path does).
export interface HttpFormFieldWire {
  name: string;
  kind: 'text' | 'file';
  value: string;
  path: string;
  contentType: string;
}

// httpclient.Body, a tagged union: `mode` selects the meaningful member, the rest are ignored. `raw` is
// the plain-text buffer; `code`/`codeLanguage` the highlighted buffer and its language (one of
// CODE_LANGUAGES). Separate buffers so switching modes never loses either text.
export interface HttpBodyWire {
  mode: HttpBodyModeWire;
  raw: string;
  code: string;
  codeLanguage: string;
  urlEncoded: HttpFieldWire[];
  formData: HttpFormFieldWire[];
  file: string;
}

// httpclient.Request, what `HttpService.Send` sends. `collectionId`/`environmentId` may be empty (a scratch
// tab has no collection; no environment may be selected); Go treats an id resolving to nothing as "no
// entries", so a deleted environment never makes a request unsendable.
export interface HttpRequestWire {
  method: HttpMethod;
  url: string;
  headers: HttpHeaderWire[];
  body: HttpBodyWire;
  collectionId: string;
  environmentId: string;
}

// Computed from resp.ProtoMajor/resp.Proto and whether a proxy applied (http.ProxyFromEnvironment).
// 'exact': HTTP/1.1, no proxy, httputil.DumpRequestOut is byte-identical to the wire. 'http2': the wire
// is binary HPACK frames; the rendering is the equivalent HTTP/1.1 form. 'proxied': HTTP/1.1 through a
// proxy, identical except the request line's target, which was the absolute URL on the wire.
export type HttpWireFidelity = 'exact' | 'http2' | 'proxied';

// The rendered exchange, mirroring Go's `httpclient.WireExchange`. Live-only: never stored in a history
// snapshot, so `HttpResponseWire.wire` is optional and a restored entry carries none.
export interface HttpWireExchange {
  /** The request as Go rendered it: exact bytes for `exact` (P9 F7), the equivalent HTTP/1.1
   *  form otherwise. Secret values are masked back to `{{name}}`. */
  request: string;
  /** Status line + headers only — the body is not duplicated here; the pane concatenates the
   *  response object it already has. Alphabetised and canonicalised by net/http (F1/F10). */
  responseHead: string;
  fidelity: HttpWireFidelity;
  /** How many distinct secret values were masked in `request` — 0 for a request using none. */
  maskedSecrets: number;
  /** True when a body was elided or truncated in `request`. */
  requestBodyElided: boolean;
}

// httpclient.Response. `body` depends on `bodyEncoding`: 'utf8' is the text, 'base64' the raw bytes, so a
// binary response survives Go's `encoding/json`.
export interface HttpResponseWire {
  status: number;
  statusText: string;
  proto: string;
  headers: HttpHeaderWire[];
  body: string;
  bodyEncoding: 'utf8' | 'base64';
  bodyBytes: number;
  bodyTruncated: boolean;
  elapsedMs: number;
  finalUrl: string;
  redirects: HttpRedirectHop[];
  /** P9 D2/D7: absent when the send failed before a response existed, a dump error occurred
   *, or this response was read back out of P8's history store (D7 strips it before Record). */
  wire?: HttpWireExchange;
}

// The tab's persisted headers table. `enabled` has no wire counterpart (a disabled header is never
// sent); it lets the builder keep an unchecked row instead of deleting it.
export const httpHeaderSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  enabled: z.boolean().default(true),
  // App-local free text, no wire counterpart: a description on every row-shaped configurable field.
  // `.default('')` so an older saved tab restores unchanged.
  description: z.string().default(''),
});
export type HttpHeaderState = z.infer<typeof httpHeaderSchema>;

// The request body's mode vocabulary. It began as Postman's Collection v2.1 `body.mode` enum (`'none' |
// 'raw' | 'urlencoded' | 'formdata' | 'file' | 'graphql'`, `raw` with a `rawLanguage` selector). A product
// decision split the selector: `raw` is plain text only, and JavaScript/JSON/HTML/XML became the top-level
// `code` mode (with `codeLanguage`). GraphQL bodies are dropped.
//
// For Postman import/export: this vocabulary does not map 1:1 onto `body.mode`. Postman's `raw` +
// `language` becomes `code` + `codeLanguage` on import (json to `'json'`) and the reverse on export; a
// Postman `graphql` body has nowhere to land and needs an explicit decision (refuse, or import as
// `code`/json). Not implemented; flagged so it is not rediscovered as silent data loss.
//
// `code` + `codeLanguage: 'json'` is a top-level `JSON` segment in RequestBodyPane.vue: a UI promotion over
// the same storage. It has no `'json'` entry in HTTP_BODY_MODES below; there is no new wire/Go value.
export const HTTP_BODY_MODES = ['none', 'raw', 'code', 'urlencoded', 'formdata', 'file'] as const;
export type HttpBodyMode = (typeof HTTP_BODY_MODES)[number];
export const httpBodyModeSchema = /*#__PURE__*/ z.enum(HTTP_BODY_MODES);

// The `code` mode's sub-selector — what used to be four of raw's five sub-languages (everything
// but Text, which is what plain `raw` now means).
export const CODE_LANGUAGES = ['javascript', 'json', 'html', 'xml'] as const;
export type HttpCodeLanguage = (typeof CODE_LANGUAGES)[number];
export const httpCodeLanguageSchema = /*#__PURE__*/ z.enum(CODE_LANGUAGES);

// Default Content-Type per code sub-language, mirroring Go's `contentTypeByCodeLanguage`
// (internal/httpclient/body.go); plain `raw` always sends text/plain.
// tests/unit/go-ts-vocabulary-parity.spec.ts guards the two tables from drifting.
export const CONTENT_TYPE_BY_CODE_LANGUAGE: Readonly<Record<HttpCodeLanguage, string>> = {
  javascript: 'application/javascript',
  json: 'application/json',
  html: 'text/html',
  xml: 'application/xml',
};

// One urlencoded row. `enabled` is builder state only, never wire state (P2 D6's rule for
// headers, reused here) — a disabled row is simply filtered out before the send args are built.
export const httpUrlEncodedFieldSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  enabled: z.boolean().default(true),
  // P22b D6: see httpHeaderSchema's own comment.
  description: z.string().default(''),
});
export type HttpUrlEncodedFieldState = z.infer<typeof httpUrlEncodedFieldSchema>;

// One form-data row: a text row uses `value`, a file row uses `path` (never bytes) plus
// `fileName`/`fileSize` so the builder renders `report.csv (1.2 MB)` without a disk round trip.
// `contentType` is the per-part override; blank means the mode default (the row's Content type field
// when set, else application/octet-stream for a file).
export const httpFormDataFieldSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  kind: /*#__PURE__*/ z.enum(['text', 'file']).default('text'),
  value: z.string().default(''),
  path: z.string().default(''),
  fileName: z.string().default(''),
  fileSize: z.number().default(0),
  contentType: z.string().default(''),
  enabled: z.boolean().default(true),
  // P22b D6: see httpHeaderSchema's own comment.
  description: z.string().default(''),
});
export type HttpFormDataFieldState = z.infer<typeof httpFormDataFieldSchema>;

// The binary (Postman `file`) body's one chosen file — path only, never bytes.
export const httpBinaryFileSchema = /*#__PURE__*/ z
  .object({ path: z.string(), name: z.string(), size: z.number() })
  .nullable()
  .default(null);
export type HttpBinaryFileState = z.infer<typeof httpBinaryFileSchema>;

// Migrations 0119 and 0120 move stored timeline and cookies pane values, so no stored tab fails to
// parse.
export const httpRequestPaneSchema = /*#__PURE__*/ z.enum([
  'params',
  'headers',
  'body',
  'settings',
]);
export type HttpRequestPane = z.infer<typeof httpRequestPaneSchema>;

// 'raw' shares its name with responseView's own 'raw' value below; the two are never rendered at
// once. Migrations 0119 and 0120 move stored timeline and cookies values to body.
export const httpResponsePaneSchema = /*#__PURE__*/ z.enum(['body', 'headers', 'history', 'raw']);
export type HttpResponsePane = z.infer<typeof httpResponsePaneSchema>;

export const httpResponseViewSchema = /*#__PURE__*/ z.enum(['pretty', 'raw']);
export type HttpResponseView = z.infer<typeof httpResponseViewSchema>;

// One nullable twin per api settings leaf: null means "inherit the global default", what an untouched
// panel carries. Not a sentinel string or an `inherited` flag: `itemId` and `binaryFile` already spell
// "absent" as null, and the wire's `*T` pointer decodes from null. Bounds are looser than
// apiSettingsSchema's (min only): a stored tab row is normalised through this schema on restore, and an
// out-of-range value must hydrate rather than drop the whole tab (repos/tabs.go drops a row on a failed
// parse). Range is enforced elsewhere without data loss: the number inputs' min/max and Go's
// Options.normalize() clamp.
export const httpRequestSettingsSchema = /*#__PURE__*/ z.object({
  httpVersion: httpVersionSchema.nullable().default(null),
  requestTimeoutMs: z.number().int().min(0).nullable().default(null),
  maxResponseMb: z.number().int().min(0).nullable().default(null),
  sslVerify: z.boolean().nullable().default(null),
  followRedirects: z.boolean().nullable().default(null),
  maxRedirects: z.number().int().min(0).nullable().default(null),
  disableCookieJar: z.boolean().nullable().default(null),
});
export type HttpRequestSettingsState = z.infer<typeof httpRequestSettingsSchema>;

// Wire shape of HttpService.Send's Options (bridge/http.go): optional keys, not nullable (Go decodes
// an absent key and `null` alike), so only overridden leaves ride along; buildSettingsWire in state.ts
// drops the nulls.
export interface HttpRequestSettingsWire {
  httpVersion?: HttpVersion;
  requestTimeoutMs?: number;
  maxResponseMb?: number;
  sslVerify?: boolean;
  followRedirects?: boolean;
  maxRedirects?: number;
  disableCookieJar?: boolean;
}

// Every field carries `.default()` so an older saved tab restores once `bodyMode` widens or a field is
// added (see `keyValueTabStateSchema`, tabs.ts); it matters because `repos/tabs.go` drops a row on a
// failed parse (`state/tabKinds.ts`'s `parseState` makes the defaults fire). No `params` array: the URL is
// the single source of truth for the query string; the Params table is a derived editor.
//
// Every body mode keeps its own buffer (flat siblings, not one nullable per-mode object): switching modes
// must not lose text, and flat keeps each field individually `.default()`-able for restore normalization.
export const httpRequestTabStateSchema = /*#__PURE__*/ z.object({
  method: httpMethodSchema.default('GET'),
  url: z.string().default(''),
  headers: /*#__PURE__*/ z.array(httpHeaderSchema).default([]),
  bodyMode: httpBodyModeSchema.default('none'),
  body: z.string().default(''),
  code: z.string().default(''),
  codeLanguage: httpCodeLanguageSchema.default('json'),
  urlEncoded: /*#__PURE__*/ z.array(httpUrlEncodedFieldSchema).default([]),
  formData: /*#__PURE__*/ z.array(httpFormDataFieldSchema).default([]),
  binaryFile: httpBinaryFileSchema,
  //   // A query param has no row to store a description on (no `params` array), so a description is
  //   // annotation over the URL's query string, keyed by param name, never input to buildQuery. A
  //   // duplicate name (`?a=1&a=2`) shares one description: a named limitation, not a second array that
  //   // could disagree with the URL.
  paramDescriptions: /*#__PURE__*/ z.record(z.string(), z.string()).default({}),
  //   // FieldRowsTable's description-column toggle, persisted per tab (a user who wants it always visible
  //   // should not re-open it on each restore); one flag shared by all four row tables (headers, params,
  //   // urlencoded, form-data).
  fieldDescriptions: z.boolean().default(false),
  //   // A saved request's identity and name, `.default()`ed so an older tab restores unchanged. `itemId` is
  //   // the bound api_items row (null = scratch, never saved); it lives here, not in the tab's `path`,
  //   // because duplicateTab copies `path` verbatim while duplicateState clears the id, leaving two
  //   // disagreeing sources and making openTab's reuse lookup activate the duplicate. `name` keeps
  //   // httpRequestTitle pure: without it a saved "Create order" would show as /v2/orders everywhere.
  itemId: z.string().nullable().default(null),
  name: z.string().default(''),
  //   // Per-request overrides of the seven api settings leaves, every leaf null (inherit) until the
  //   // Settings panel is touched. `.default({})` does not type-check against the pinned zod; the
  //   // seven-null literal is behaviourally identical.
  settings: httpRequestSettingsSchema.default({
    httpVersion: null,
    requestTimeoutMs: null,
    maxResponseMb: null,
    sslVerify: null,
    followRedirects: null,
    maxRedirects: null,
    disableCookieJar: null,
  }),
  requestPane: httpRequestPaneSchema.default('params'),
  responsePane: httpResponsePaneSchema.default('body'),
  responseView: httpResponseViewSchema.default('pretty'),
  // 0 = "the default half" — PanelSplitter's own convention for "no explicit size saved yet".
  requestPaneHeight: z.number().int().min(0).default(0),
});

export type HttpRequestTabState = z.infer<typeof httpRequestTabStateSchema>;

export function defaultHttpRequestTabState(): HttpRequestTabState {
  return httpRequestTabStateSchema.parse({});
}

// One shared table, rendered inline beside the status chip: the 4xx/5xx case is the one where a hover
// should not be required. Catalog keys only; the text lives in en.json and `t(` runs at call time. No Go
// mirror.
export const STATUS_HINT_KEYS: Readonly<Record<number, MessageKey>> = {
  200: 'shared.http.statusHint.code200.tooltip',
  201: 'shared.http.statusHint.code201.tooltip',
  202: 'shared.http.statusHint.code202.tooltip',
  204: 'shared.http.statusHint.code204.tooltip',
  301: 'shared.http.statusHint.code301.tooltip',
  302: 'shared.http.statusHint.code302.tooltip',
  304: 'shared.http.statusHint.code304.tooltip',
  400: 'shared.http.statusHint.code400.tooltip',
  401: 'shared.http.statusHint.code401.tooltip',
  403: 'shared.http.statusHint.code403.tooltip',
  404: 'shared.http.statusHint.code404.tooltip',
  405: 'shared.http.statusHint.code405.tooltip',
  408: 'shared.http.statusHint.code408.tooltip',
  409: 'shared.http.statusHint.code409.tooltip',
  413: 'shared.http.statusHint.code413.tooltip',
  415: 'shared.http.statusHint.code415.tooltip',
  422: 'shared.http.statusHint.code422.tooltip',
  429: 'shared.http.statusHint.code429.tooltip',
  500: 'shared.http.statusHint.code500.tooltip',
  501: 'shared.http.statusHint.code501.tooltip',
  502: 'shared.http.statusHint.code502.tooltip',
  503: 'shared.http.statusHint.code503.tooltip',
  504: 'shared.http.statusHint.code504.tooltip',
};

/** A per-code sentence, falling back to a class-level one for a code not in the table. */
export function statusHint(status: number): string {
  const known = STATUS_HINT_KEYS[status];
  if (known) return t(known);
  if (status >= 100 && status < 200) return t('shared.http.statusHint.informational.tooltip');
  if (status >= 200 && status < 300) return t('shared.http.statusHint.code200.tooltip');
  if (status >= 300 && status < 400) return t('shared.http.statusHint.redirected.tooltip');
  if (status >= 400 && status < 500) return t('shared.http.statusHint.clientError.tooltip');
  if (status >= 500 && status < 600) return t('shared.http.statusHint.serverError.tooltip');
  return t('shared.http.statusHint.unknown.tooltip');
}

export function statusClass(status: number): 'info' | 'ok' | 'warn' | 'error' {
  if (status >= 100 && status < 200) return 'info';
  if (status >= 200 && status < 300) return 'ok';
  if (status >= 300 && status < 400) return 'warn';
  return 'error';
}

// statusClass's sibling. Three surfaces need the map (request view's method chip/select, response history
// chip, collections tree's per-row chip) and `http/**` may not import `views/**` (biome.json), so it lives
// here. Takes a plain `string`, not HttpMethod: an imported PROPFIND needs a token, not a throw. A
// four-family map (PUT and PATCH share a family) cannot express five distinct methods, so a seven-method
// (plus 'other') token set, each aliased in tokens.css to a hue from the twelve-colour connection palette,
// replaces it.
const METHOD_TOKEN: Readonly<Record<string, MethodToken>> = {
  GET: 'get',
  POST: 'post',
  PUT: 'put',
  PATCH: 'patch',
  DELETE: 'delete',
  HEAD: 'head',
  OPTIONS: 'options',
};

export type MethodToken =
  | 'get'
  | 'post'
  | 'put'
  | 'patch'
  | 'delete'
  | 'head'
  | 'options'
  | 'other';

export function httpMethodToken(method: string): MethodToken {
  return METHOD_TOKEN[method.toUpperCase()] ?? 'other';
}
