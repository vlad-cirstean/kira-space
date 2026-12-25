/**
 * Rust source reading for the GPUI style checks: crate layers, comment, string and test masking,
 * and call-chain walking. No parser library: the checks need token boundaries, not a syntax tree.
 */
import { readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { git, ROOT } from '../dedup/config';
import { cargoMetadata } from './cargo';

export interface Crate {
  name: string;
  layer: string;
  files: SourceFile[];
}

export interface SourceFile {
  path: string;
  /** Source with comments, string contents and test items blanked; lines and columns unmoved. */
  code: string;
  /** The source as is, for site messages. */
  lines: string[];
}

const RAW_STRING = /(?:b|c)?r(#*)"/y;
const CHAR_LITERAL = /'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'/uy;

/** What the token starting at `i` blanks, `[from, to)`, and where the next one starts. */
interface Token {
  blank: [number, number];
  next: number;
}

function lineComment(text: string, i: number): Token | undefined {
  if (!text.startsWith('//', i)) return;
  const end = text.indexOf('\n', i);
  const next = end < 0 ? text.length : end;
  return { blank: [i, next], next };
}

function blockComment(text: string, i: number): Token | undefined {
  if (!text.startsWith('/*', i)) return;
  const mark = /\/\*|\*\//g;
  mark.lastIndex = i + 2;
  let depth = 1;
  for (let m = mark.exec(text); m; m = mark.exec(text)) {
    depth += m[0] === '/*' ? 1 : -1;
    if (depth === 0) return { blank: [i, mark.lastIndex], next: mark.lastIndex };
  }
  return { blank: [i, text.length], next: text.length };
}

function rawString(text: string, i: number): Token | undefined {
  if (/\w/.test(text[i - 1] ?? '')) return;
  RAW_STRING.lastIndex = i;
  const raw = RAW_STRING.exec(text);
  if (!raw) return;
  const body = i + raw[0].length;
  const close = text.indexOf(`"${raw[1]}`, body);
  const end = close < 0 ? text.length : close;
  return { blank: [body, end], next: end + 1 + raw[1].length };
}

function stringLiteral(text: string, i: number): Token | undefined {
  if (text[i] !== '"') return;
  let end = i + 1;
  while (end < text.length && text[end] !== '"') end += text[end] === '\\' ? 2 : 1;
  return { blank: [i + 1, end], next: end + 1 };
}

/** A lifetime has no closing quote, so it matches nothing. */
function charLiteral(text: string, i: number): Token | undefined {
  CHAR_LITERAL.lastIndex = i;
  const lit = CHAR_LITERAL.exec(text);
  if (!lit) return;
  return { blank: [i + 1, i + lit[0].length - 1], next: i + lit[0].length };
}

const TOKENS = [lineComment, blockComment, rawString, stringLiteral, charLiteral];
const TOKEN_START = /[/"'bcr]/g;

/** Blanks comments and the insides of string and char literals. Quotes stay. */
export function maskLiterals(text: string): string {
  const out = text.split('');
  TOKEN_START.lastIndex = 0;
  for (let m = TOKEN_START.exec(text); m; m = TOKEN_START.exec(text)) {
    const at = m.index;
    let token: Token | undefined;
    for (const read of TOKENS) token ??= read(text, at);
    if (!token) continue;
    for (let i = token.blank[0]; i < token.blank[1]; i++) if (out[i] !== '\n') out[i] = ' ';
    TOKEN_START.lastIndex = token.next;
  }
  return out.join('');
}

const OPEN = '([{';
const CLOSE = ')]}';

/** Index after the bracket that closes the one at `from`, else the end of `code`. */
export function closing(code: string, from: number): number {
  let depth = 0;
  for (let i = from; i < code.length; i++) {
    if (OPEN.includes(code[i])) depth++;
    else if (CLOSE.includes(code[i]) && --depth === 0) return i + 1;
  }
  return code.length;
}

const TEST_ATTR = /#(!?)\[\s*cfg\s*\(\s*(?:test\s*\)|all\s*\(\s*test\b[^\]]*\))\s*\]/g;
const ITEM_KEYWORD =
  /^(?:pub\b|fn\b|mod\b|impl\b|struct\b|enum\b|use\b|const\b|static\b|trait\b|type\b|unsafe\b|async\b|extern\b|let\b|macro_rules\b|thread_local\b)/;

/** End of the item starting at `from`: its block, its `;`, or for a field or arm its `,`. */
function itemEnd(code: string, from: number): number {
  const keyword = ITEM_KEYWORD.test(code.slice(from, from + 16));
  let depth = 0;
  for (let i = from; i < code.length; i++) {
    const c = code[i];
    if (c === '{' && depth === 0) {
      const end = closing(code, i);
      // `use a::{b, c};` and `let x = S { .. };` run on past the brace.
      const semi = /\s*;/y;
      semi.lastIndex = end;
      return semi.test(code) ? semi.lastIndex : end;
    }
    if (OPEN.includes(c)) depth++;
    else if (CLOSE.includes(c)) {
      if (depth === 0) return i;
      depth--;
    } else if (depth === 0 && (c === ';' || (c === ',' && !keyword))) return i + 1;
  }
  return code.length;
}

/** Blanks `#[cfg(test)]` items of masked code and names the modules they keep in other files. */
export function maskTests(masked: string): { code: string; modules: string[] } {
  const out = masked.split('');
  const modules: string[] = [];
  TEST_ATTR.lastIndex = 0;
  for (let m = TEST_ATTR.exec(masked); m; m = TEST_ATTR.exec(masked)) {
    let from = m.index + m[0].length;
    for (;;) {
      while (/\s/.test(masked[from] ?? '')) from++;
      if (!masked.startsWith('#[', from)) break;
      from = closing(masked, from + 1);
    }
    const end = m[1] ? masked.length : itemEnd(masked, from);
    const external = /^(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/.exec(masked.slice(from, end));
    if (external) modules.push(external[1]);
    for (let i = m.index; i < end; i++) if (out[i] !== '\n') out[i] = ' ';
    TEST_ATTR.lastIndex = end;
  }
  return { code: out.join(''), modules };
}

export function sourceFile(path: string, text: string): SourceFile & { modules: string[] } {
  const { code, modules } = maskTests(maskLiterals(text));
  return { path, code, lines: text.split('\n'), modules };
}

/** Drops the files a `#[cfg(test)] mod x;` of another file declares, with their children. */
function withoutTestFiles(files: (SourceFile & { modules: string[] })[]): SourceFile[] {
  const gone = files.flatMap((f) => {
    const dir = /(?:^|\/)(?:mod|lib|main)\.rs$/.test(f.path)
      ? dirname(f.path)
      : f.path.replace(/\.rs$/, '');
    return f.modules.map((m) => `${dir}/${m}`);
  });
  return files.filter((f) => !gone.some((g) => f.path === `${g}.rs` || f.path.startsWith(`${g}/`)));
}

/** Every workspace crate with a layer, with its tracked and new `src` files. */
export async function loadCrates(): Promise<Crate[]> {
  const { packages } = await cargoMetadata(true);
  return packages.flatMap((p) => {
    const layer = p.metadata?.kira?.layer;
    if (!layer) return [];
    const src = `${relative(ROOT, dirname(p.manifest_path))}/src/*.rs`;
    const paths = git(['ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', src])
      .split('\0')
      .filter(Boolean);
    const files = paths.flatMap((path) => {
      try {
        return [sourceFile(path, readFileSync(join(ROOT, path), 'utf8'))];
      } catch (e) {
        // Deleted but still in the index.
        if ((e as NodeJS.ErrnoException).code === 'ENOENT') return [];
        throw e;
      }
    });
    return [{ name: p.name, layer, files: withoutTestFiles(files) }];
  });
}

/** Index of the `;` that ends the statement going on at `from`, else the end of `code`. */
export function statementEnd(code: string, from: number): number {
  for (let i = from; i < code.length; i++) {
    if ('([{'.includes(code[i])) i = closing(code, i) - 1;
    else if (code[i] === ';') return i;
  }
  return code.length;
}

export const lineAt = (code: string, index: number): number =>
  code.slice(0, index).split('\n').length;

export interface Link {
  name: string;
  /** The text between the call's parentheses, as `[from, to)`. */
  args: [number, number];
}

/** The method calls chained on the expression that ends at `from`. */
export function chain(code: string, from: number): Link[] {
  const links: Link[] = [];
  const step = /\s*(?:\?\s*)?\.\s*(\w+)\s*(?:::<[^()]*>)?\s*(\()?/y;
  step.lastIndex = from;
  for (let m = step.exec(code); m; m = step.exec(code)) {
    if (!m[2]) continue;
    const open = step.lastIndex - 1;
    const end = closing(code, open);
    links.push({ name: m[1], args: [open + 1, end - 1] });
    step.lastIndex = end;
  }
  return links;
}
