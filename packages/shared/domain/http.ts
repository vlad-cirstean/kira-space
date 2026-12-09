import { type MessageKey, t } from '@theme/i18n';
import { z } from 'zod';
import { BINDING_OFF, bindingSchema } from './environments';

import { type HttpVersion, httpVersionSchema } from './settings';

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

export type HttpBodyModeWire = 'none' | 'raw' | 'code' | 'urlencoded' | 'formdata' | 'file';

export interface HttpFieldWire {
  name: string;
  value: string;
}

// `kind === 'file'`: `path` is an absolute local path and `value` is ignored; file bytes never
// cross the bridge.
export interface HttpFormFieldWire {
  name: string;
  kind: 'text' | 'file';
  value: string;
  path: string;
  contentType: string;
}

export interface HttpBodyWire {
  mode: HttpBodyModeWire;
  raw: string;
  code: string;
  codeLanguage: string;
  urlEncoded: HttpFieldWire[];
  formData: HttpFormFieldWire[];
  file: string;
}

// httpclient.Request, what `HttpService.Send` sends.
export interface HttpRequestWire {
  method: HttpMethod;
  url: string;
  headers: HttpHeaderWire[];
  body: HttpBodyWire;
  collectionId: string;
  environmentId: string;
}

// Computed from resp.ProtoMajor/resp.Proto and whether a proxy applied (http.ProxyFromEnvironment).
export type HttpWireFidelity = 'exact' | 'http2' | 'proxied';

// Rendered exchange, mirroring Go's `httpclient.WireExchange`. Live-only: never stored in history,
// so a restored entry carries none.
export interface HttpWireExchange {
  /**
   * The request as Go rendered it: exact bytes for `exact`, HTTP/1.1 form otherwise. Secret values
   * are masked back to `{{name}}`.
   */
  request: string;
  /**
   * Status line and headers only; the pane concatenates the response object it has. Alphabetised by
   * net/http.
   */
  responseHead: string;
  fidelity: HttpWireFidelity;
  /** Distinct secret values masked in `request`. */
  maskedSecrets: number;
  requestBodyElided: boolean;
}

// `body` depends on `bodyEncoding`: 'utf8' is text, 'base64' raw bytes, so a binary response
// survives `encoding/json`.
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
  /**
   * Absent when the send failed before a response, a dump error occurred, or the response was read
   * from history.
   */
  wire?: HttpWireExchange;
}

// Persisted headers table. `enabled` has no wire counterpart (a disabled header is never sent); it
// keeps an unchecked row instead of deleting it.
export const httpHeaderSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  enabled: z.boolean().default(true),
  // App-local free text, no wire counterpart. `.default('')` so an older saved tab restores
  // unchanged.
  description: z.string().default(''),
});
export type HttpHeaderState = z.infer<typeof httpHeaderSchema>;

// `raw` is plain text only; JavaScript/JSON/HTML/XML are the `code` mode with `codeLanguage`.
// Postman import maps `raw` + `language` to `code` + `codeLanguage` and back; a `graphql` body has
// no landing and is dropped, unimplemented so it is not rediscovered as silent data loss. `code` +
// `json` is a UI promotion in RequestBodyPane.vue: no `'json'` entry here, no new wire value.
export const HTTP_BODY_MODES = ['none', 'raw', 'code', 'urlencoded', 'formdata', 'file'] as const;
export type HttpBodyMode = (typeof HTTP_BODY_MODES)[number];
export const httpBodyModeSchema = /*#__PURE__*/ z.enum(HTTP_BODY_MODES);

// Four of raw's five sub-languages: everything but Text, which plain `raw` means.
export const CODE_LANGUAGES = ['javascript', 'json', 'html', 'xml'] as const;
export type HttpCodeLanguage = (typeof CODE_LANGUAGES)[number];
export const httpCodeLanguageSchema = /*#__PURE__*/ z.enum(CODE_LANGUAGES);

export const CONTENT_TYPE_BY_CODE_LANGUAGE: Readonly<Record<HttpCodeLanguage, string>> = {
  javascript: 'application/javascript',
  json: 'application/json',
  html: 'text/html',
  xml: 'application/xml',
};

// `enabled` is builder state only, never wire: a disabled row is filtered out before the send args
// are built.
export const httpUrlEncodedFieldSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  enabled: z.boolean().default(true),
  // See httpHeaderSchema's own comment.
  description: z.string().default(''),
});
export type HttpUrlEncodedFieldState = z.infer<typeof httpUrlEncodedFieldSchema>;

// Text rows use `value`, file rows `path` (never bytes) plus `fileName`/`fileSize` so the builder
// renders `report.csv (1.2 MB)` without a disk round trip.
export const httpFormDataFieldSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  kind: /*#__PURE__*/ z.enum(['text', 'file']).default('text'),
  value: z.string().default(''),
  path: z.string().default(''),
  fileName: z.string().default(''),
  fileSize: z.number().default(0),
  contentType: z.string().default(''),
  enabled: z.boolean().default(true),
  // See httpHeaderSchema's own comment.
  description: z.string().default(''),
});
export type HttpFormDataFieldState = z.infer<typeof httpFormDataFieldSchema>;

// Path only, never bytes.
export const httpBinaryFileSchema = /*#__PURE__*/ z
  .object({ path: z.string(), name: z.string(), size: z.number() })
  .nullable()
  .default(null);
export type HttpBinaryFileState = z.infer<typeof httpBinaryFileSchema>;

// Migrations 0119 and 0120 move stored timeline and cookies values, so no stored tab fails to
// parse.
export const httpRequestPaneSchema = /*#__PURE__*/ z.enum([
  'params',
  'headers',
  'body',
  'settings',
]);
export type HttpRequestPane = z.infer<typeof httpRequestPaneSchema>;

// 'raw' also names responseView's 'raw' below; never rendered together. Migrations 0119/0120 move
// stored timeline and cookies values to body.
export const httpResponsePaneSchema = /*#__PURE__*/ z.enum(['body', 'headers', 'history', 'raw']);
export type HttpResponsePane = z.infer<typeof httpResponsePaneSchema>;

export const httpResponseViewSchema = /*#__PURE__*/ z.enum(['pretty', 'raw']);
export type HttpResponseView = z.infer<typeof httpResponseViewSchema>;

// Looser than apiSettingsSchema's: an out-of-range stored value must hydrate, since repos/tabs.go
// drops a row on a failed parse.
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

export interface HttpRequestSettingsWire {
  httpVersion?: HttpVersion;
  requestTimeoutMs?: number;
  maxResponseMb?: number;
  sslVerify?: boolean;
  followRedirects?: boolean;
  maxRedirects?: number;
  disableCookieJar?: boolean;
}

// Every field has `.default()` so older saved tabs restore as fields are added; repos/tabs.go drops
// a row on a failed parse.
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
  // Descriptions annotate the URL's query string by param name and never feed buildQuery; a
  // duplicate name (`?a=1&a=2`) shares one description.
  paramDescriptions: /*#__PURE__*/ z.record(z.string(), z.string()).default({}),
  // Description-column toggle, persisted per tab, shared by all four row tables.
  fieldDescriptions: z.boolean().default(false),
  // Request identity; `.default()`ed so older tabs restore. `itemId` (null = scratch) lives
  // here, not in `path`: duplicateTab copies `path` but duplicateState clears the id.
  itemId: z.string().nullable().default(null),
  name: z.string().default(''),
  // Environment a scratch tab reads; a saved request reads its collection's binding.
  environment: bindingSchema,
  // Per-request overrides of the seven api settings, null (inherit) until the Settings panel is
  // touched. `.default({})` does not type-check against the pinned zod.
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
  // 0 = "the default half", PanelSplitter's convention for no saved size.
  requestPaneHeight: z.number().int().min(0).default(0),
});

export type HttpRequestTabState = z.infer<typeof httpRequestTabStateSchema>;

export function defaultHttpRequestTabState(): HttpRequestTabState {
  return httpRequestTabStateSchema.parse({ environment: BINDING_OFF });
}

// Catalog keys only; text lives in en.json and `t(` runs at call time. No Go mirror.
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

// A four-family map cannot express five distinct methods; seven tokens plus 'other', each aliased
// in tokens.css to a connection-palette hue, replace it.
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
