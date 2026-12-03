import type { MessageKey } from '@theme/i18n';
import { Parser } from 'htmlparser2';
import { createScanner, type FormattingOptions, format, visit } from 'jsonc-parser';

export type BeautifyMode = 'indented' | 'compact';

/** A failure message as catalog key plus params: text is resolved on the main thread, so a
 *  worker never loads the catalog runtime. */
export interface CatalogReason {
  key: MessageKey;
  params?: Record<string, string | number>;
}

export interface BeautifyResult {
  /** The reformatted text, or the input unchanged when `ok` is false. */
  text: string;
  ok: boolean;
  /** Present only when `ok` is false ('Invalid JSON at offset 4021.'). Shown on the status line. */
  reason?: CatalogReason;
}

// ---------------------------------------------------------------------------------------------
// JSON — lossless through jsonc-parser: `format` edits only whitespace between tokens and compact
// copies each token's source slice, so a number stays byte-identical (numeric(20,6) survives).
// Never JSON.parse/JSON.stringify (U181). `format` accepts any text, so validation runs first; the
// library's own `applyEdits` is quadratic, so edits are applied in one pass.
// ---------------------------------------------------------------------------------------------

const STRICT = { disallowComments: true, allowTrailingComma: false, allowEmptyContent: false };
const INDENTED: FormattingOptions = {
  tabSize: 2,
  insertSpaces: true,
  eol: '\n',
  insertFinalNewline: false,
  keepLines: false,
};

/** First syntax error offset, null when valid, 'deep' when nesting overflows the stack. */
function firstError(text: string): number | null | 'deep' {
  let offset: number | null = null;
  try {
    visit(
      text,
      {
        onError: (_error, at) => {
          offset ??= at;
        },
      },
      STRICT,
    );
  } catch (err) {
    if (err instanceof RangeError) return 'deep';
    throw err;
  }
  return offset;
}

function indented(text: string): string {
  const parts: string[] = [];
  let at = 0;
  for (const edit of format(text, undefined, INDENTED)) {
    parts.push(text.slice(at, edit.offset), edit.content);
    at = edit.offset + edit.length;
  }
  parts.push(text.slice(at));
  return parts.join('');
}

// jsonc-parser's `SyntaxKind` is an ambient const enum, unusable under verbatimModuleSyntax.
const KIND_LINE_BREAK_TRIVIA = 14;
const KIND_TRIVIA = 15;
const KIND_EOF = 17;

function compact(text: string): string {
  const scanner = createScanner(text, false);
  const parts: string[] = [];
  for (let kind = scanner.scan(); kind !== KIND_EOF; kind = scanner.scan()) {
    if (kind === KIND_TRIVIA || kind === KIND_LINE_BREAK_TRIVIA) continue;
    const start = scanner.getTokenOffset();
    parts.push(text.slice(start, start + scanner.getTokenLength()));
  }
  return parts.join('');
}

const NESTED_TOO_DEEP: CatalogReason = { key: 'studio.beautify.nestedTooDeep.error' };

/** Used by detect.ts's `json` gate (§5b) — the one definition of "is this JSON" in the app. */
export function scanJson(text: string): { ok: boolean; offset?: number } {
  const err = firstError(text);
  if (err === null) return { ok: true };
  return err === 'deep' ? { ok: false } : { ok: false, offset: err };
}

export function beautifyJson(text: string, mode: BeautifyMode): BeautifyResult {
  const err = firstError(text);
  if (err === 'deep') return { text, ok: false, reason: NESTED_TOO_DEEP };
  if (err !== null) {
    return {
      text,
      ok: false,
      reason: { key: 'studio.beautify.invalidJson.error', params: { offset: err } },
    };
  }
  try {
    return { text: mode === 'indented' ? indented(text) : compact(text), ok: true };
  } catch (e) {
    if (e instanceof RangeError) return { text, ok: false, reason: NESTED_TOO_DEEP };
    throw e;
  }
}

/** JSON text re-indented with its values byte-identical, or null when it is not JSON. */
export function indentJson(text: string): string | null {
  const r = beautifyJson(text, 'indented');
  return r.ok ? r.text : null;
}

/** `indentJson`, or the text itself when it is not JSON. */
export function prettyJson(text: string): string {
  return indentJson(text) ?? text;
}

// ---------------------------------------------------------------------------------------------
// XML / HTML — htmlparser2 (xmlMode) finds the constructs; every node keeps its exact source
// slice, so output is lossless. The parser never fails and its event indices are not always the
// construct's end (close tag, PI, DOCTYPE subset), so the walk tracks `done` itself and refuses
// input the parser skipped or passed on as text.
// ---------------------------------------------------------------------------------------------

const VOID_ELEMENTS = new Set([
  'area',
  'base',
  'br',
  'col',
  'embed',
  'hr',
  'img',
  'input',
  'link',
  'meta',
  'source',
  'track',
  'wbr',
]);
/** Deeper than any real document; caps htmlparser2's own O(depth) stack work. */
const MAX_XML_DEPTH = 1000;

interface XmlElement {
  name: string;
  open: string;
  close: string | null;
  children: XmlNode[];
}
type XmlNode = XmlElement | { raw: string; text: boolean };

class XmlScanError extends Error {
  constructor(readonly reason: CatalogReason) {
    super(reason.key);
  }
}
const fail = (key: MessageKey, params?: CatalogReason['params']): never => {
  throw new XmlScanError({ key, params });
};

function parseXmlTree(text: string): XmlNode[] {
  const root: XmlNode[] = [];
  const stack: XmlElement[] = [];
  const children = () => stack.at(-1)?.children ?? root;
  let done = 0;
  let ending = false;
  const endOf = (close: string, from: number) => {
    const i = text.indexOf(close, from);
    return i < 0 ? text.length : i + close.length;
  };
  // Input the parser skipped: a stray close tag, or a tag cut off by end of input.
  const skipped = (at: number): never => {
    if (!text.startsWith('</', at))
      return fail('studio.beautify.unterminatedTag.error', { offset: at });
    const found = text.slice(at, endOf('>', at));
    if (found.endsWith('/>'))
      return fail('studio.beautify.malformedClosingTag.error', { offset: at });
    const top = stack.at(-1);
    if (top)
      return fail('studio.beautify.mismatchedClose.error', {
        expected: `<${top.name}>`,
        found,
        offset: at,
      });
    return fail('studio.beautify.unmatchedClose.error', { tag: found, offset: at });
  };
  /** Source from `done` to `end`; null when an earlier event already took it. */
  const take = (end = p.endIndex + 1): string | null => {
    if (p.startIndex > done) skipped(done);
    if (end <= done) return null;
    const raw = text.slice(done, end);
    done = end;
    return raw;
  };
  const leaf = (
    end: number | undefined,
    terminator: string,
    key: MessageKey,
    params: CatalogReason['params'] = {},
  ) => {
    const start = done;
    const raw = take(end);
    if (raw === null) return;
    if (!raw.endsWith(terminator)) fail(key, { ...params, offset: start });
    children().push({ raw, text: false });
  };
  const p: Parser = new Parser(
    {
      onopentag(name) {
        const raw = take();
        if (raw === null) return;
        const el: XmlElement = { name, open: raw, close: null, children: [] };
        children().push(el);
        if (raw.endsWith('/>') || VOID_ELEMENTS.has(name.toLowerCase())) return;
        if (stack.length >= MAX_XML_DEPTH) fail('studio.beautify.nestedTooDeep.error');
        stack.push(el);
      },
      onclosetag(name, implied) {
        const top = stack.at(-1);
        if (top?.name !== name) return; // void or self-closing: never pushed
        if (!implied) {
          const start = done;
          top.close = take(endOf('>', done)); // endIndex stops at the name
          if (top.close?.endsWith('/>'))
            fail('studio.beautify.malformedClosingTag.error', { offset: start });
          stack.pop();
          return;
        }
        if (done < text.length && p.startIndex > done) skipped(done);
        if (ending)
          fail('studio.beautify.unclosedTag.error', { tag: `<${name}>`, offset: text.length });
        fail('studio.beautify.mismatchedClose.error', {
          expected: `<${name}>`,
          found: text.slice(done, endOf('>', done)),
          offset: done,
        });
      },
      ontext() {
        const start = done;
        const raw = take();
        if (raw === null) return;
        const lt = raw.indexOf('<'); // a construct the parser gave up on
        if (lt < 0) {
          children().push({ raw, text: true });
          return;
        }
        const offset = start + lt;
        if (raw[lt + 1] === '?') fail('studio.beautify.unterminatedInstruction.error', { offset });
        if (/^<!doctype/i.test(raw.slice(lt, lt + 9)))
          fail('studio.beautify.unterminatedDeclaration.error', { keyword: 'DOCTYPE', offset });
        fail('studio.beautify.malformedTag.error', { offset });
      },
      oncomment: () => leaf(undefined, '-->', 'studio.beautify.unterminatedComment.error'),
      oncdatastart: () =>
        leaf(undefined, ']]>', 'studio.beautify.unterminatedSection.error', { keyword: 'CDATA' }),
      onprocessinginstruction(name) {
        if (name[0] === '?')
          return leaf(endOf('?>', done + 2), '?>', 'studio.beautify.unterminatedInstruction.error');
        if (!/^<!doctype/i.test(text.slice(done, done + 9)))
          fail('studio.beautify.malformedTag.error', { offset: done });
        // The parser ends a declaration at its first `>`; an internal subset runs to `]>`.
        const subset = /^[^>[]*\[/.test(text.slice(done, p.endIndex + 1));
        const t = subset ? ']>' : '>';
        leaf(
          subset ? endOf(t, done) : undefined,
          t,
          'studio.beautify.unterminatedDeclaration.error',
          {
            keyword: 'DOCTYPE',
          },
        );
      },
    },
    { xmlMode: true, decodeEntities: false },
  );
  p.write(text);
  ending = true;
  p.end();
  if (done < text.length) skipped(done);
  return root;
}

function tryParseXml(
  text: string,
): { ok: true; nodes: XmlNode[] } | { ok: false; reason: CatalogReason } {
  try {
    return { ok: true, nodes: parseXmlTree(text) };
  } catch (err) {
    if (err instanceof XmlScanError) return { ok: false, reason: err.reason };
    throw err;
  }
}

/** Used by detect.ts's `xml` gate (§5b): true only when every tag balances. */
export function scanXml(text: string): { ok: boolean } {
  return { ok: tryParseXml(text).ok };
}

function renderXml(nodes: XmlNode[], mode: BeautifyMode, depth: number, out: string[]): void {
  const pad = mode === 'indented' ? '  '.repeat(depth) : '';
  for (const node of nodes) {
    if ('text' in node) {
      if (node.text) {
        if (/^[ \t\r\n]*$/.test(node.raw)) continue;
        out.push(pad + (mode === 'indented' ? node.raw.trim() : node.raw));
      } else {
        out.push(pad + node.raw);
      }
      continue;
    }
    out.push(pad + node.open);
    if (node.close === null) continue;
    renderXml(node.children, mode, depth + 1, out);
    out.push(pad + node.close);
  }
}

export function beautifyXml(text: string, mode: BeautifyMode): BeautifyResult {
  const r = tryParseXml(text);
  if (!r.ok) return { text, ok: false, reason: r.reason };
  const out: string[] = [];
  renderXml(r.nodes, mode, 0, out);
  return { text: out.join(mode === 'indented' ? '\n' : ''), ok: true };
}
