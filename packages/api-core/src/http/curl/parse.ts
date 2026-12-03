import {
  HTTP_METHODS,
  type HttpBinaryFileState,
  type HttpCodeLanguage,
  type HttpFormDataFieldState,
  type HttpHeaderState,
  type HttpRequestTabState,
  type HttpUrlEncodedFieldState,
} from '@kira/shared/domain/http';
import { explicitContentType } from '../headers';
import { type CurlFlagId, expandShortCluster, type FlagSpec, lookupFlag } from './flags';
import { type CurlWarning, tokenize } from './tokenize';

export interface ParsedCurl {
  /** Only the fields a curl command can express; the caller patches a freshly opened tab. */
  state: Pick<
    HttpRequestTabState,
    | 'method'
    | 'url'
    | 'headers'
    | 'bodyMode'
    | 'body'
    | 'code'
    | 'codeLanguage'
    | 'urlEncoded'
    | 'formData'
    | 'binaryFile'
  >;
  warnings: CurlWarning[];
}

interface RawDataPiece {
  id: 'data' | 'data-raw' | 'data-binary' | 'data-urlencode';
  text: string;
}

function basename(path: string): string {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
}

/**
 * UTF-8 base64 that never throws: `btoa` alone throws outside Latin-1 and encodes codepoints as
 * Latin-1, not the UTF-8 bytes curl sends.
 */
function utf8Base64(s: string): string {
  const bytes = new TextEncoder().encode(s);
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

/**
 * Splits the raw, possibly percent-encoded text, so an encoded '=' never collides with the
 * separator.
 */
function parseAsKeyValue(piece: string): { name: string; value: string } | null {
  const eq = piece.indexOf('=');
  if (eq <= 0) return null;
  return { name: piece.slice(0, eq), value: piece.slice(eq + 1) };
}

/**
 * Inverse of generate.ts's `goQueryEscape`, so a re-send does not double-encode; a malformed
 * %-sequence stays literal (untrusted input).
 */
function decodeQueryComponent(s: string): string {
  try {
    return decodeURIComponent(s.replace(/\+/g, ' '));
  } catch {
    return s;
  }
}

/**
 * `-d`/`--data-raw` pieces are wire-ready, so an unescaped `&` separates fields; `--data-urlencode`
 * values are literal and never split.
 */
function toUrlEncodedRows(pieces: readonly RawDataPiece[]): HttpUrlEncodedFieldState[] {
  const rows: HttpUrlEncodedFieldState[] = [];
  for (const piece of pieces) {
    // Other data pieces arrive percent-encoded by `toCurl` and still decode, or a re-send
    // double-encodes.
    const isDataUrlencode = piece.id === 'data-urlencode';
    const subPieces = isDataUrlencode ? [piece.text] : piece.text.split('&');
    for (const sub of subPieces) {
      const kv = parseAsKeyValue(sub);
      rows.push({
        name: isDataUrlencode ? (kv?.name ?? '') : decodeQueryComponent(kv?.name ?? ''),
        value: isDataUrlencode ? (kv?.value ?? '') : decodeQueryComponent(kv?.value ?? ''),
        enabled: true,
        description: '',
      });
    }
  }
  return rows;
}

function codeLanguageForContentType(contentType: string): HttpCodeLanguage | null {
  const type = contentType.split(';')[0].trim().toLowerCase();
  if (type === 'application/json' || type.endsWith('+json')) return 'json';
  if (type === 'application/xml' || type === 'text/xml' || type.endsWith('+xml')) return 'xml';
  if (type === 'text/html') return 'html';
  if (type === 'application/javascript' || type === 'text/javascript') return 'javascript';
  return null;
}

/**
 * What curl puts on the query for `-G --data-urlencode`, measured from curl 8.5.0: space is `+`,
 * hex lowercase, only `A-Za-z0-9-._~` pass.
 */
function encodeDataUrlencodePiece(text: string): string {
  const eq = text.indexOf('=');
  const content = eq === -1 ? text : text.slice(eq + 1);
  let encoded = '';
  for (const byte of new TextEncoder().encode(content)) {
    const ch = String.fromCharCode(byte);
    if (/[A-Za-z0-9\-._~]/.test(ch)) encoded += ch;
    else if (byte === 0x20) encoded += '+';
    else encoded += `%${byte.toString(16).padStart(2, '0')}`;
  }
  return eq > 0 ? `${text.slice(0, eq)}=${encoded}` : encoded;
}

function dataUrlencodeIsFile(value: string): boolean {
  if (value.startsWith('@') || value.startsWith('=@')) return true;
  const eq = value.indexOf('=');
  const at = value.indexOf('@');
  return at !== -1 && (eq === -1 || at < eq);
}

/**
 * The argv loop's shared state, so `handle` and its helpers lift out of `parseCurl` as module
 * functions.
 */
interface CurlAccumulator {
  warnings: CurlWarning[];
  requestFlagValue: string | undefined;
  headFlag: boolean;
  uploadFilePath: string | undefined;
  getFlag: boolean;
  urlFlagValue: string | undefined;
  headerRows: HttpHeaderState[];
  nonFlagArgs: string[];
  rawDataPieces: RawDataPiece[];
  formFields: HttpFormDataFieldState[];
  sawFormFlag: boolean;
}

function pushHeader(acc: CurlAccumulator, name: string, value: string): void {
  acc.headerRows.push({ name, value, enabled: true, description: '' });
}

function handleHeaderFlag(acc: CurlAccumulator, raw: string): void {
  const colon = raw.indexOf(':');
  if (colon !== -1) {
    const name = raw.slice(0, colon).trim();
    const value = raw.slice(colon + 1).replace(/^ /, '');
    if (name === '') {
      acc.warnings.push({
        kind: 'header-malformed',
        detail: { key: 'workbench.apiImport.headerNoName.body', params: { raw } },
      });
    } else {
      pushHeader(acc, name, value);
    }
    return;
  }
  // Curl's `Name;` form sends an empty-valued header.
  if (raw.endsWith(';')) {
    pushHeader(acc, raw.slice(0, -1).trim(), '');
    return;
  }
  acc.warnings.push({
    kind: 'header-malformed',
    detail: { key: 'workbench.apiImport.headerNoColon.body', params: { raw } },
  });
}

function handleFormFlag(acc: CurlAccumulator, id: 'form' | 'form-string', raw: string): void {
  const eq = raw.indexOf('=');
  if (eq === -1) {
    acc.formFields.push({
      name: raw,
      kind: 'text',
      value: '',
      path: '',
      fileName: '',
      fileSize: 0,
      contentType: '',
      enabled: true,
      description: '',
    });
    return;
  }
  const name = raw.slice(0, eq);
  const rest = raw.slice(eq + 1);

  // --form-string gives '@', '<', ';type=' no special meaning: the remainder is the literal value.
  if (id === 'form-string') {
    acc.formFields.push({
      name,
      kind: 'text',
      value: rest,
      path: '',
      fileName: '',
      fileSize: 0,
      contentType: '',
      enabled: true,
      description: '',
    });
    return;
  }

  const segments = rest.split(';');
  const content = segments[0];
  let contentType = '';
  let hasFilenameOverride = false;
  for (const segment of segments.slice(1)) {
    const segEq = segment.indexOf('=');
    if (segEq === -1) continue;
    const key = segment.slice(0, segEq).trim();
    const value = segment.slice(segEq + 1);
    if (key === 'type') contentType = value;
    else if (key === 'filename') hasFilenameOverride = true;
  }

  if (content.startsWith('@')) {
    // Send's "no file chosen" refusal then covers it until the user re-picks the file; the name is
    // for display.
    const path = content.slice(1);
    acc.warnings.push({
      kind: 'unresolved-file',
      detail: {
        key: 'workbench.apiImport.fileRef.body',
        params: { flag: '-F', value: `${name}=@${path}` },
      },
    });
    acc.formFields.push({
      name,
      kind: 'file',
      value: '',
      path: '',
      fileName: basename(path),
      fileSize: 0,
      contentType,
      enabled: true,
      description: '',
    });
  } else if (content.startsWith('<')) {
    acc.warnings.push({
      kind: 'form-file-content',
      detail: { key: 'workbench.apiImport.formFileContent.body', params: { raw } },
    });
    return;
  } else {
    acc.formFields.push({
      name,
      kind: 'text',
      value: content,
      path: '',
      fileName: '',
      fileSize: 0,
      contentType,
      enabled: true,
      description: '',
    });
  }
  if (hasFilenameOverride) {
    acc.warnings.push({
      kind: 'form-filename',
      detail: { key: 'workbench.apiImport.formFilename.body', params: { raw } },
    });
  }
}

function handle(
  acc: CurlAccumulator,
  spec: FlagSpec,
  raw: string,
  value: string | undefined,
): void {
  if (spec.category === 'ignored') return;
  if (spec.category === 'warned') {
    acc.warnings.push({
      kind: 'unsupported-flag',
      detail: { key: 'workbench.apiImport.unsupportedFlag.body', params: { raw } },
    });
    return;
  }
  const id = spec.id as CurlFlagId;
  const v = value ?? '';
  switch (id) {
    case 'request':
      acc.requestFlagValue = v;
      return;
    case 'head':
      acc.headFlag = true;
      return;
    case 'upload-file':
      acc.uploadFilePath = v;
      return;
    case 'get':
      acc.getFlag = true;
      return;
    case 'url':
      acc.urlFlagValue = v;
      return;
    case 'header':
      handleHeaderFlag(acc, v);
      return;
    case 'user-agent':
      pushHeader(acc, 'User-Agent', v);
      return;
    case 'referer':
      pushHeader(acc, 'Referer', v);
      return;
    case 'cookie':
      if (v.includes('=')) {
        pushHeader(acc, 'Cookie', v);
      } else {
        acc.warnings.push({
          kind: 'unsupported-flag',
          detail: {
            key: 'workbench.apiImport.cookieJar.body',
            params: { flag: '-b/--cookie', value: v },
          },
        });
      }
      return;
    case 'user':
      if (v.includes('{{')) {
        // Keep the header unencoded and warn instead of destroying the reference.
        pushHeader(acc, 'Authorization', `Basic ${v}`);
        acc.warnings.push({
          kind: 'credential-in-command',
          detail: {
            key: 'workbench.apiImport.userVariable.body',
            params: {
              flag: '-u/--user',
              value: v,
              reference: '{{variable}}',
              example: 'user:pass',
              pipe: '{{name | base64}}',
            },
          },
        });
        return;
      }
      pushHeader(acc, 'Authorization', `Basic ${utf8Base64(v)}`);
      acc.warnings.push({
        kind: 'credential-in-command',
        detail: { key: 'workbench.apiImport.credential.body', params: { flag: '-u/--user' } },
      });
      return;
    case 'oauth2-bearer':
      pushHeader(acc, 'Authorization', `Bearer ${v}`);
      acc.warnings.push({
        kind: 'credential-in-command',
        detail: {
          key: 'workbench.apiImport.credential.body',
          params: { flag: '--oauth2-bearer' },
        },
      });
      return;
    case 'json':
      // curl's --json is --data-binary plus these headers; --data-raw never treats a leading `@` as
      // a file.
      pushHeader(acc, 'Content-Type', 'application/json');
      pushHeader(acc, 'Accept', 'application/json');
      acc.rawDataPieces.push({ id: 'data-binary', text: v });
      return;
    case 'data':
    case 'data-raw':
    case 'data-binary':
    case 'data-urlencode':
      acc.rawDataPieces.push({ id, text: v });
      return;
    case 'form':
    case 'form-string':
      acc.sawFormFlag = true;
      handleFormFlag(acc, id, v);
      return;
  }
}

/** A `--flag=value` token split into flag and inline value; `--flag value` has none. */
function splitInlineValue(token: string): { token: string; inlineValue: string | undefined } {
  if (!token.startsWith('--')) return { token, inlineValue: undefined };
  const eq = token.indexOf('=');
  if (eq === -1) return { token, inlineValue: undefined };
  return { token: token.slice(0, eq), inlineValue: token.slice(eq + 1) };
}

/**
 * Expands a short cluster (`-sL`) or warns on an unknown flag; always consumes one slot since the
 * arity is unknown.
 */
function handleUnrecognizedToken(
  acc: CurlAccumulator,
  token: string,
  raw: string,
  i: number,
): number {
  const cluster = !token.startsWith('--') ? expandShortCluster(token) : null;
  if (cluster) {
    for (const flag of cluster) {
      const clusterSpec = lookupFlag(flag);
      if (clusterSpec) handle(acc, clusterSpec, flag, undefined);
    }
    return i + 1;
  }
  // An unknown flag is assumed valueless: assuming a value would eat the URL.
  acc.warnings.push({
    kind: 'unknown-flag',
    detail: { key: 'workbench.apiImport.unknownFlag.body', params: { raw } },
  });
  return i + 1;
}

/**
 * One flag slot (caller handles non-flags); returns the next index, 1 or 2 slots by arity and
 * inline value.
 */
function consumeFlagToken(acc: CurlAccumulator, argv: readonly string[], i: number): number {
  const raw = argv[i];
  const { token, inlineValue } = splitInlineValue(raw);
  const spec = lookupFlag(token);
  if (!spec) return handleUnrecognizedToken(acc, token, raw, i);
  if (spec.arity === 0) {
    handle(acc, spec, raw, undefined);
    return i + 1;
  }
  if (inlineValue !== undefined) {
    handle(acc, spec, raw, inlineValue);
    return i + 1;
  }
  handle(acc, spec, raw, argv[i + 1]);
  return i + 2;
}

function parseArgv(acc: CurlAccumulator, argv: readonly string[]): void {
  let i = 0;
  while (i < argv.length) {
    const raw = argv[i];
    if (raw.length === 0 || raw[0] !== '-' || raw === '-') {
      acc.nonFlagArgs.push(raw);
      i += 1;
      continue;
    }
    i = consumeFlagToken(acc, argv, i);
  }
}

/**
 * Method precedence: `-X` > `-I`/`--head` > `-T`/`--upload-file` > `-G`/`--get` > data/form flag >
 * GET.
 */
function resolveMethod(acc: CurlAccumulator): string {
  if (acc.requestFlagValue !== undefined) {
    const upper = acc.requestFlagValue.toUpperCase();
    if ((HTTP_METHODS as readonly string[]).includes(upper)) return upper;
    acc.warnings.push({
      kind: 'method-coerced',
      detail: {
        key: 'workbench.apiImport.methodCoerced.body',
        params: { method: acc.requestFlagValue, fallback: 'GET' },
      },
    });
    return 'GET';
  }
  if (acc.headFlag) return 'HEAD';
  if (acc.uploadFilePath !== undefined) return 'PUT';
  if (acc.getFlag) return 'GET';
  if (acc.rawDataPieces.length > 0 || acc.sawFormFlag) return 'POST';
  return 'GET';
}

/**
 * URL pick, extra-URL warning and `-G` query merge; the merge empties `acc.rawDataPieces`, so it
 * runs here first.
 */
function resolveUrl(acc: CurlAccumulator): string {
  let url = acc.urlFlagValue ?? acc.nonFlagArgs[0] ?? '';
  const extraCount =
    acc.urlFlagValue !== undefined
      ? acc.nonFlagArgs.length
      : Math.max(0, acc.nonFlagArgs.length - 1);
  if (extraCount > 0) {
    acc.warnings.push({
      kind: 'multiple-urls',
      detail: { key: 'workbench.apiImport.multipleUrls.body', params: { count: extraCount } },
    });
  }
  if (url === '') {
    acc.warnings.push({ kind: 'no-url', detail: { key: 'workbench.apiImport.noUrl.body' } });
  }

  // A piece that would read a local file is dropped with a warning.
  if (acc.getFlag && acc.rawDataPieces.length > 0) {
    const queryText = filterLiteralPieces(acc)
      .map((p) => (p.id === 'data-urlencode' ? encodeDataUrlencodePiece(p.text) : p.text))
      .join('&');
    acc.rawDataPieces.length = 0;
    if (queryText !== '') url += (url.includes('?') ? '&' : '?') + queryText;
  }
  return url;
}

interface BodyResolution {
  bodyMode: HttpRequestTabState['bodyMode'];
  bodyRaw: string;
  bodyCode: string;
  codeLanguage: HttpCodeLanguage;
  urlEncodedRows: HttpUrlEncodedFieldState[];
  binaryFile: HttpBinaryFileState;
}

function noBody(): BodyResolution {
  return {
    bodyMode: 'none',
    bodyRaw: '',
    bodyCode: '',
    codeLanguage: 'json',
    urlEncodedRows: [],
    binaryFile: null,
  };
}

/** Drops the three file-inlining piece shapes with a warning each. */
function filterLiteralPieces(acc: CurlAccumulator): RawDataPiece[] {
  const literalPieces: RawDataPiece[] = [];
  for (const piece of acc.rawDataPieces) {
    if (piece.id === 'data' && piece.text.startsWith('@')) {
      acc.warnings.push({
        kind: 'data-file-inline',
        detail: {
          key: 'workbench.apiImport.fileInlineStripped.body',
          params: { flag: '-d', value: piece.text },
        },
      });
      continue;
    }
    if (piece.id === 'data-binary' && piece.text.startsWith('@')) {
      acc.warnings.push({
        kind: 'data-file-inline',
        detail: {
          key: 'workbench.apiImport.fileInline.body',
          params: { flag: '--data-binary', value: piece.text },
        },
      });
      continue;
    }
    if (piece.id === 'data-urlencode' && dataUrlencodeIsFile(piece.text)) {
      acc.warnings.push({
        kind: 'data-file-inline',
        detail: {
          key: 'workbench.apiImport.fileInline.body',
          params: { flag: '--data-urlencode', value: piece.text },
        },
      });
      continue;
    }
    literalPieces.push(piece);
  }
  return literalPieces;
}

function decideBodyFromPieces(acc: CurlAccumulator, literalPieces: RawDataPiece[]): BodyResolution {
  if (literalPieces.length === 0) return noBody();

  const contentType = explicitContentType(acc.headerRows);
  const allKeyValue = literalPieces.every((p) => parseAsKeyValue(p.text) !== null);
  const joined = () => literalPieces.map((p) => p.text).join('&');

  if (contentType !== undefined) {
    if (
      contentType.split(';')[0].trim().toLowerCase() === 'application/x-www-form-urlencoded' &&
      allKeyValue
    ) {
      return {
        ...noBody(),
        bodyMode: 'urlencoded',
        urlEncodedRows: toUrlEncodedRows(literalPieces),
      };
    }
    const lang = codeLanguageForContentType(contentType);
    if (lang) return { ...noBody(), bodyMode: 'code', codeLanguage: lang, bodyCode: joined() };
    return { ...noBody(), bodyMode: 'raw', bodyRaw: joined() };
  }
  if (allKeyValue) {
    return { ...noBody(), bodyMode: 'urlencoded', urlEncodedRows: toUrlEncodedRows(literalPieces) };
  }
  // No Content-Type means curl sent urlencoded, while raw defaults to text/plain: add the header
  // and name it.
  pushHeader(acc, 'Content-Type', 'application/x-www-form-urlencoded');
  acc.warnings.push({
    kind: 'implied-content-type',
    detail: {
      key: 'workbench.apiImport.impliedContentType.body',
      params: { type: 'application/x-www-form-urlencoded', header: 'Content-Type' },
    },
  });
  return { ...noBody(), bodyMode: 'raw', bodyRaw: joined() };
}

/**
 * Body-mode dispatch: formdata, lone `--data-binary @path` as `file`, other data, then bare `-T`;
 * runs after `resolveUrl`.
 */
function resolveBodyMode(acc: CurlAccumulator): BodyResolution {
  // `--data-binary @path` as the only data piece is a whole-body file, i.e. `file` mode.
  const onlyBinaryFile =
    acc.rawDataPieces.length === 1 &&
    acc.formFields.length === 0 &&
    acc.rawDataPieces[0].id === 'data-binary' &&
    acc.rawDataPieces[0].text.startsWith('@');

  if (acc.formFields.length > 0) {
    return { ...noBody(), bodyMode: 'formdata' };
  }
  if (onlyBinaryFile) {
    const path = acc.rawDataPieces[0].text.slice(1);
    acc.warnings.push({
      kind: 'unresolved-file',
      detail: {
        key: 'workbench.apiImport.fileRef.body',
        params: { flag: '--data-binary', value: `@${path}` },
      },
    });
    return {
      ...noBody(),
      bodyMode: 'file',
      binaryFile: { path: '', name: basename(path), size: 0 },
    };
  }
  if (acc.rawDataPieces.length > 0) {
    return decideBodyFromPieces(acc, filterLiteralPieces(acc));
  }
  if (acc.uploadFilePath !== undefined) {
    // -T/--upload-file's path comes from pasted text, not a file this app resolved.
    acc.warnings.push({
      kind: 'unresolved-file',
      detail: {
        key: 'workbench.apiImport.fileRef.body',
        params: { flag: '-T', value: acc.uploadFilePath },
      },
    });
    return {
      ...noBody(),
      bodyMode: 'file',
      binaryFile: { path: '', name: basename(acc.uploadFilePath), size: 0 },
    };
  }
  return noBody();
}

/** Splits method, URL and body-mode resolution so each carries only its own complexity score. */
function resolveMethodAndBody(acc: CurlAccumulator): ParsedCurl {
  const method = resolveMethod(acc);
  const url = resolveUrl(acc);
  const body = resolveBodyMode(acc);

  return {
    state: {
      method: method as HttpRequestTabState['method'],
      url,
      headers: acc.headerRows,
      bodyMode: body.bodyMode,
      body: body.bodyMode === 'raw' ? body.bodyRaw : '',
      code: body.bodyMode === 'code' ? body.bodyCode : '',
      codeLanguage: body.codeLanguage,
      urlEncoded: body.bodyMode === 'urlencoded' ? body.urlEncodedRows : [],
      formData: body.bodyMode === 'formdata' ? acc.formFields : [],
      binaryFile: body.binaryFile,
    },
    warnings: acc.warnings,
  };
}

export function parseCurl(text: string): ParsedCurl | { error: string } {
  const tokenized = tokenize(text);
  if (!tokenized.ok) return { error: tokenized.error };

  const acc: CurlAccumulator = {
    warnings: [...tokenized.warnings],
    requestFlagValue: undefined,
    headFlag: false,
    uploadFilePath: undefined,
    getFlag: false,
    urlFlagValue: undefined,
    headerRows: [],
    nonFlagArgs: [],
    rawDataPieces: [],
    formFields: [],
    sawFormFlag: false,
  };

  parseArgv(acc, tokenized.argv);
  return resolveMethodAndBody(acc);
}
