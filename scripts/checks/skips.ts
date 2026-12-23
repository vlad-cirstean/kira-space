#!/usr/bin/env bun
/**
 * TODO and test-skip guard. Usage: bun run lint:skips [--update]
 * Hard fail, no baseline: focused or declared-skipped tests (`.only`, `.fixme`, `.todo`, `xit`,
 * `fit`, `test.skip('title', fn)`), Rust `#[ignore]`, `todo!` and `unimplemented!`. Ratcheted per
 * file, lower-only: runtime skips (`test.skip(cond)`, Go `t.Skip*`), Rust lint suppressions
 * (`#[allow(`, `#[expect(`) and TODO/FIXME/XXX/HACK markers.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, ROOT } from '../dedup/config';
import { type Metrics, runRatchet } from './ratchet';

export type Hit =
  | { kind: 'hard'; why: string }
  | { kind: 'skip.ts' | 'skip.go' | 'allow.rs' | 'todo' };

const EXT = /\.(?:go|rs|ts|mts|mjs|js|vue|sh|cjs)$/;
const EXCLUDED =
  /^(?:docs\/history\/|docs\/design\/|apps\/kira-space\/tests\/contract\/|packages\/shared\/protocol\/wire|packages\/git-ipc\/src\/generated\/|apps\/kira-space-gpui\/crates\/kira-wire\/src\/generated\/|apps\/kira-space-gpui\/vendor\/)|(?:^|\/)testdata\//;
/** Files whose own pattern or cases contain the marker words. */
const TODO_ALLOW = new Set([
  'site/scripts/docsRules.ts',
  'site/scripts/docsRules.spec.ts',
  'scripts/checks/skips.ts',
  'scripts/checks/skips.spec.ts',
]);

const TEST_OBJ = String.raw`(?:\w*[tT]est|it|describe)(?:\.describe)?`;
const ONLY = new RegExp(String.raw`\b${TEST_OBJ}\.only\(`);
const FIXME_TODO = new RegExp(String.raw`\b${TEST_OBJ}\.(?:fixme|todo)\(`);
const BARE = /(?<![\w.$])(?:xit|xdescribe|xtest|fit|fdescribe)\(/;
const DESCRIBE_SKIP = /\bdescribe(?:\.describe)?\.skip\(/;
const TEST_SKIP = new RegExp(String.raw`\b${TEST_OBJ}\.skip\(\s*(.*)$`);
const RUNTIME_SKIP = new RegExp(String.raw`\b(?:${TEST_OBJ}\.skipIf|[tT]estInfo\.skip)\(`);
const GO_SKIP = /\.(?:Skip|Skipf|SkipNow)\(/;
const MARKER = /\b(?:TODO|FIXME|XXX|HACK)\b/;
const RS_IGNORE = /#!?\[\s*(?:cfg_attr\s*\(.*?,\s*)?ignore\b/;
const RS_UNFINISHED = /\b(?:todo|unimplemented)!\s*[([{]/;
const RS_ALLOW = /#!?\[\s*(?:cfg_attr\s*\(.*?,\s*)?(?:allow|expect)\s*\(/;
const RS_COMMENT_LINE = /^\s*(?:\/\/|\/\*|\*\s)/;
const COMMENT_LINE = /^\s*(?:\/\/|\/\*|\*|#)/;

/** True when `index` sits inside a quoted string (unescaped quote parity before it). */
function inString(line: string, index: number): boolean {
  let quote = '';
  for (let i = 0; i < index; i++) {
    const c = line[i];
    if (c === '\\') i++;
    else if (quote) {
      if (c === quote) quote = '';
    } else if (c === "'" || c === '"' || c === '`') quote = c;
  }
  return quote !== '';
}

/** Matches of `re` that are code, not inside a string literal. */
function codeMatch(re: RegExp, line: string): RegExpExecArray | null {
  const m = re.exec(line);
  return m && !inString(line, m.index) ? m : null;
}

function classifyRust(line: string): Hit[] {
  if (RS_COMMENT_LINE.test(line)) return [];
  // Only `"` quotes a string in Rust (`'` also marks lifetimes); a `'"'` char opens none.
  const code = line.replaceAll(`'"'`, "'_'").replaceAll("'", ' ');
  const hits: Hit[] = [];
  if (codeMatch(RS_IGNORE, code)) hits.push({ kind: 'hard', why: '#[ignore] skips a test' });
  if (codeMatch(RS_UNFINISHED, code))
    hits.push({ kind: 'hard', why: 'todo!/unimplemented! is unfinished code' });
  if (codeMatch(RS_ALLOW, code)) hits.push({ kind: 'allow.rs' });
  return hits;
}

/** Classifies one line; `next` is the following line, for a call whose arguments wrap. */
export function classifyLine(path: string, line: string, next = ''): Hit[] {
  const hits: Hit[] = [];
  if (!TODO_ALLOW.has(path) && MARKER.test(line)) hits.push({ kind: 'todo' });
  if (path.endsWith('.rs')) return [...hits, ...classifyRust(line)];
  if (COMMENT_LINE.test(line)) return hits;
  if (path.endsWith('.go')) {
    if (GO_SKIP.test(line)) hits.push({ kind: 'skip.go' });
    return hits;
  }
  if (path.endsWith('.sh')) return hits;
  if (codeMatch(ONLY, line)) hits.push({ kind: 'hard', why: '.only focuses a test' });
  if (codeMatch(FIXME_TODO, line)) hits.push({ kind: 'hard', why: '.fixme/.todo marks a test' });
  if (codeMatch(BARE, line)) hits.push({ kind: 'hard', why: 'x/f test alias' });
  if (codeMatch(DESCRIBE_SKIP, line)) {
    hits.push({ kind: 'hard', why: 'describe.skip' });
    return hits;
  }
  const skip = codeMatch(TEST_SKIP, line);
  if (skip) {
    const arg = skip[1].trim() === '' ? next.trim() : skip[1];
    // A string-literal first argument declares a skipped test; a condition is a runtime skip.
    if (/^(['"`])(?:(?!\1)[^\\]|\\.)*\1\s*,/.test(arg)) {
      hits.push({ kind: 'hard', why: "test.skip('title', fn) declares a skipped test" });
    } else hits.push({ kind: 'skip.ts' });
  } else if (codeMatch(RUNTIME_SKIP, line)) hits.push({ kind: 'skip.ts' });
  return hits;
}

interface Found {
  file: string;
  line: number;
  text: string;
}

async function measure() {
  const files = git(['ls-files', '-z'])
    .split('\0')
    .filter((f) => f && EXT.test(f) && !EXCLUDED.test(f));
  const metrics: Metrics = {};
  const where = new Map<string, Found[]>();
  const hard: string[] = [];
  for (const file of files) {
    const lines = readFileSync(join(ROOT, file), 'utf8').split('\n');
    lines.forEach((text, i) => {
      for (const h of classifyLine(file, text, lines[i + 1] ?? '')) {
        const found = { file, line: i + 1, text: text.trim() };
        if (h.kind === 'hard') {
          hard.push(`${file}:${i + 1}: ${h.why}: ${found.text}`);
          continue;
        }
        const key = `${h.kind}:${file}`;
        metrics[key] = (metrics[key] ?? 0) + 1;
        where.set(key, [...(where.get(key) ?? []), found]);
      }
    });
  }
  return { metrics, hard, where };
}

async function main(): Promise<number> {
  let hard: string[] = [];
  const code = await runRatchet({
    name: 'lint:skips',
    baselinePath: join(ROOT, 'scripts', 'checks', 'baselines', 'skips.json'),
    measure: async () => {
      const m = await measure();
      hard = m.hard;
      return {
        metrics: m.metrics,
        detail: (k) => (m.where.get(k) ?? []).map((f) => `${f.file}:${f.line}: ${f.text}`),
      };
    },
  });
  for (const h of hard) console.error(`lint:skips: ${h}`);
  return hard.length > 0 ? 1 : code;
}

if (import.meta.main) process.exit(await main());
