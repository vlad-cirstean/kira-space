import type { BeautifyMode, BeautifyResult } from '../../../beautify';
// Support module for ejson.ts's Mongo-shell-literal scanner: object/array node shape, the
// container parse loop (open bracket, empty check, key/value/comma loop, close bracket) and the
// indented/compact renderer. The shell grammar tolerates a trailing comma and normalizes an
// unquoted/single-quoted key through JSON.stringify (the caller's keyText). A spelling-preserving
// raw-slice re-encoder: plain JSON no longer goes through here (P797: jsonc-parser).

export type RawNode =
  | { kind: 'literal'; raw: string }
  | { kind: 'object'; members: { keyRaw: string; value: RawNode }[] }
  | { kind: 'array'; items: RawNode[] };

export interface Cursor {
  text: string;
  i: number;
}

function isWs(c: string | undefined): boolean {
  return c === ' ' || c === '\t' || c === '\n' || c === '\r';
}

export function skipWs(c: Cursor): void {
  while (isWs(c.text[c.i])) c.i++;
}

export interface ContainerGrammar<C extends { text: string; i: number }> {
  /** Present for an object container, absent for an array — parseContainer reads which shape to
   *  parse (and which bracket pair) from this alone. Owns its own leading whitespace skip. */
  parseKey?: (c: C) => string;
  parseValue: (c: C) => RawNode;
  skipWs: (c: C) => void;
  error: (offset: number) => Error;
}

/** After one member/item, consumes its trailing separator: `,` (continuing the loop, or closing
 *  right there if a close bracket follows: trailing comma allowed), the close bracket
 *  itself (`done: true`), or neither (a scan error). Shared by the object and array loops below,
 *  which differ only in what they parse before calling this. */
function consumeSeparator<C extends { text: string; i: number }>(
  c: C,
  close: string,
  grammar: Pick<ContainerGrammar<C>, 'skipWs' | 'error'>,
): { done: boolean } {
  grammar.skipWs(c);
  if (c.text[c.i] === ',') {
    c.i++;
    grammar.skipWs(c);
    if (c.text[c.i] === close) {
      c.i++;
      return { done: true };
    }
    return { done: false };
  }
  if (c.text[c.i] === close) {
    c.i++;
    return { done: true };
  }
  throw grammar.error(c.i);
}

function parseObjectContainer<C extends { text: string; i: number }>(
  c: C,
  parseKey: (c: C) => string,
  grammar: ContainerGrammar<C>,
): RawNode {
  const members: { keyRaw: string; value: RawNode }[] = [];
  if (c.text[c.i] === '}') {
    c.i++;
    return { kind: 'object', members };
  }
  for (;;) {
    const keyRaw = parseKey(c);
    grammar.skipWs(c);
    if (c.text[c.i] !== ':') throw grammar.error(c.i);
    c.i++;
    members.push({ keyRaw, value: grammar.parseValue(c) });
    if (consumeSeparator(c, '}', grammar).done) break;
  }
  return { kind: 'object', members };
}

function parseArrayContainer<C extends { text: string; i: number }>(
  c: C,
  grammar: ContainerGrammar<C>,
): RawNode {
  const items: RawNode[] = [];
  if (c.text[c.i] === ']') {
    c.i++;
    return { kind: 'array', items };
  }
  for (;;) {
    items.push(grammar.parseValue(c));
    if (consumeSeparator(c, ']', grammar).done) break;
  }
  return { kind: 'array', items };
}

/** Parses an object (`grammar.parseKey` present) or array (absent) from `c`, positioned at its
 *  opening bracket, over the grammar's own key/value/error primitives. */
export function parseContainer<C extends { text: string; i: number }>(
  c: C,
  grammar: ContainerGrammar<C>,
): RawNode {
  c.i++; // opening bracket
  grammar.skipWs(c);
  return grammar.parseKey
    ? parseObjectContainer(c, grammar.parseKey, grammar)
    : parseArrayContainer(c, grammar);
}

/** Reindented, one member/item per line. `keyText` formats an object member's raw key text. */
function renderIndented(node: RawNode, keyText: (raw: string) => string): string {
  const out: string[] = [];
  build(node, 0);
  return out.join('');

  function build(n: RawNode, depth: number): void {
    const pad = '  '.repeat(depth);
    const padIn = '  '.repeat(depth + 1);
    if (n.kind === 'literal') {
      out.push(n.raw);
      return;
    }
    if (n.kind === 'object') {
      if (n.members.length === 0) {
        out.push('{}');
        return;
      }
      out.push('{\n');
      n.members.forEach((m, idx) => {
        out.push(padIn, keyText(m.keyRaw), ': ');
        build(m.value, depth + 1);
        if (idx < n.members.length - 1) out.push(',');
        out.push('\n');
      });
      out.push(pad, '}');
      return;
    }
    if (n.items.length === 0) {
      out.push('[]');
      return;
    }
    out.push('[\n');
    n.items.forEach((item, idx) => {
      out.push(padIn);
      build(item, depth + 1);
      if (idx < n.items.length - 1) out.push(',');
      out.push('\n');
    });
    out.push(pad, ']');
  }
}

/** Single line, no whitespace. Same `keyText` contract as renderIndented. */
function renderCompact(node: RawNode, keyText: (raw: string) => string): string {
  const out: string[] = [];
  build(node);
  return out.join('');

  function build(n: RawNode): void {
    if (n.kind === 'literal') {
      out.push(n.raw);
      return;
    }
    if (n.kind === 'object') {
      out.push('{');
      n.members.forEach((m, idx) => {
        if (idx > 0) out.push(',');
        out.push(keyText(m.keyRaw), ':');
        build(m.value);
      });
      out.push('}');
      return;
    }
    out.push('[');
    n.items.forEach((item, idx) => {
      if (idx > 0) out.push(',');
      build(item);
    });
    out.push(']');
  }
}

// ---------------------------------------------------------------------------------------------
// ejson.ts's tryParseShellText/beautifyShellText: parse, then reindent or flatten.
// ---------------------------------------------------------------------------------------------

export type ParseResult = { ok: true; node: RawNode } | { ok: false; offset: number };

/** Parses `text` in full: one value via `parseValue`, trailing whitespace via `skipWs`, then
 *  requires every remaining character consumed — anything left over is `new ErrorClass(offset)` at
 *  that final position, the same "trailing content" error `parseValue`'s own grammar throws for a
 *  mid-parse defect. Catches `ErrorClass` and stack-overflow `RangeError` only (never a stray bug
 *  in `parseValue`, which still throws through). */
export function tryParse<C extends Cursor, E extends Error & { offset: number }>(
  text: string,
  parseValue: (c: C) => RawNode,
  skipWsFn: (c: C) => void,
  ErrorClass: new (offset: number) => E,
): ParseResult {
  const c = { text, i: 0 } as C;
  try {
    const node = parseValue(c);
    skipWsFn(c);
    if (c.i !== text.length) throw new ErrorClass(c.i);
    return { ok: true, node };
  } catch (err) {
    if (err instanceof ErrorClass) return { ok: false, offset: err.offset };
    // Recursive descent overflows the stack on extreme nesting: same refusal as a syntax error.
    if (err instanceof RangeError) return { ok: false, offset: c.i };
    throw err;
  }
}

/** Beautify/Minify for a `tryParse`-shaped scanner: parse, then reindent (`indented`) or flatten
 *  (`compact`) the result with `keyText`. */
export function beautifyWith(
  text: string,
  mode: BeautifyMode,
  tryParseText: (text: string) => ParseResult,
  keyText: (raw: string) => string,
): BeautifyResult {
  const r = tryParseText(text);
  if (!r.ok) {
    return {
      text,
      ok: false,
      reason: { key: 'studio.beautify.invalidDocument.error', params: { offset: r.offset } },
    };
  }
  try {
    const rendered =
      mode === 'indented' ? renderIndented(r.node, keyText) : renderCompact(r.node, keyText);
    return { text: rendered, ok: true };
  } catch (err) {
    if (err instanceof RangeError)
      return { text, ok: false, reason: { key: 'studio.beautify.nestedTooDeep.error' } };
    throw err;
  }
}
