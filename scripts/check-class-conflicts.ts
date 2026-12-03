#!/usr/bin/env bun
/**
 * Catches a same-`twMerge`-group cascade fight between a static `class` token and a conditional literal on the same
 * element, plus a self-conflicting static class set: a plain-CSS habit ("keep the base class, add an override beside
 * it") that twMerge does not dedupe like CSS specificity did.
 *
 * Method: parse every `.vue` file's `<template>` with `@vue/compiler-sfc`'s `parse()`. `descriptor.template.ast` carries
 * each `:class` expression as a Babel-shaped AST, so `exp.ast` is walked directly with no second TypeScript parse.
 *
 * For each element with a static `class="..."` attribute:
 *   - Skip when the `:class` root expression is a call to `cn(...)`: the runtime merge reconciles it.
 *   - Otherwise check the static tokens and every literal in the `:class` expression (every string literal, plus every
 *     string/identifier object-property key, a class-toggle map's names) against theme's `cn()`.
 *   - Fail 1 (static-conflict): merging the static tokens against themselves changes the set.
 *   - Fail 2 (static-vs-conditional): merging the static tokens plus one conditional literal drops a static token (the
 *     literal silently wins the cascade).
 *
 * Registration self-check: every `--text-*`/`--spacing-*`/`--radius-*`/`--shadow-*`/`--animate-*`/`--leading-*` name
 * declared in `PT/tailwind-core.css`'s and git-ui's `theme/git.css`'s `@theme` block must sort into its own twMerge group,
 * asserted against the real merge functions.
 *
 * Run: `bun scripts/check-class-conflicts.ts`.
 * /
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import {
  type ElementNode,
  type IfBranchNode,
  NodeTypes,
  type RootNode,
  type TemplateChildNode,
} from '@vue/compiler-core';
import { parse as parseSFC } from '@vue/compiler-sfc';
import { cn } from '../packages/theme/src/lib/utils';

const REPO_ROOT = join(import.meta.dir, '..');

const SCAN_DIRS = [
  'apps/kira-space/frontend/src',
  'packages/theme/src',
  'packages/workbench/src',
  'packages/git-ui/src',
];

interface Hit {
  file: string;
  line: number;
  kind: 'static-conflict' | 'static-vs-conditional' | 'registration';
  staticTokens: string;
  conditional: string;
}

function listVueFiles(dir: string, out: string[]): void {
  let entries: string[];
  try {
    entries = readdirSync(dir);
  } catch {
    return;
  }
  for (const entry of entries) {
    if (entry === 'node_modules' || entry === 'dist' || entry.startsWith('.')) continue;
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      listVueFiles(full, out);
    } else if (entry.endsWith('.vue')) {
      out.push(full);
    }
  }
}

function tokensOf(s: string): string[] {
  return s.trim().split(/\s+/).filter(Boolean);
}

function mergeTokens(tokens: string[]): string[] {
  if (tokens.length === 0) return [];
  return tokensOf(cn(tokens.join(' ')));
}

function sameSet(a: string[], b: string[]): boolean {
  const sa = [...new Set(a)].sort();
  const sb = [...new Set(b)].sort();
  if (sa.length !== sb.length) return false;
  return sa.every((v, i) => v === sb[i]);
}

/** Walks a Babel-shaped AST (compiler-sfc's own `:class` expression parse), not a Vue-template AST
 *  -- generic recursive structural walk, no dedicated visitor package needed for two node kinds. */
function collectLiterals(node: unknown, out: string[]): void {
  if (node === null || typeof node !== 'object') return;
  if (Array.isArray(node)) {
    for (const n of node) collectLiterals(n, out);
    return;
  }
  const n = node as Record<string, unknown>;
  if (n.type === 'StringLiteral' && typeof n.value === 'string') {
    out.push(n.value);
  }
  if (n.type === 'ObjectProperty') {
    const key = n.key as Record<string, unknown> | undefined;
    if (key?.type === 'StringLiteral' && typeof key.value === 'string') {
      out.push(key.value);
    } else if (!n.computed && key?.type === 'Identifier' && typeof key.name === 'string') {
      out.push(key.name);
    }
  }
  for (const k of Object.keys(n)) {
    if (
      k === 'loc' ||
      k === 'start' ||
      k === 'end' ||
      k === 'range' ||
      k === 'leadingComments' ||
      k === 'trailingComments'
    ) {
      continue;
    }
    const v = n[k];
    if (v && typeof v === 'object') collectLiterals(v, out);
  }
}

function isCnRootCall(ast: unknown): boolean {
  const n = ast as Record<string, unknown> | null;
  if (n?.type !== 'CallExpression') return false;
  const callee = n.callee as Record<string, unknown> | undefined;
  return callee?.type === 'Identifier' && callee.name === 'cn';
}

function findClassAttrs(node: ElementNode): {
  staticClass: string;
  classExpAst: unknown;
  line: number;
} {
  let staticClass = '';
  let classExpAst: unknown = null;
  let line = node.loc.start.line;
  for (const p of node.props) {
    if (p.type === NodeTypes.ATTRIBUTE && p.name === 'class') {
      staticClass = p.value?.content ?? '';
      line = p.loc.start.line;
    }
    if (
      p.type === NodeTypes.DIRECTIVE &&
      p.name === 'bind' &&
      p.arg?.type === NodeTypes.SIMPLE_EXPRESSION &&
      p.arg.content === 'class'
    ) {
      classExpAst = p.exp?.type === NodeTypes.SIMPLE_EXPRESSION ? (p.exp.ast ?? null) : null;
      line = p.loc.start.line;
    }
  }
  return { staticClass, classExpAst, line };
}

// Fail 1 (§3.1): merging the static tokens against themselves changes the set.
function checkStaticSelfConflict(
  staticTokens: string[],
  relPath: string,
  line: number,
  hits: Hit[],
): void {
  if (!sameSet(mergeTokens(staticTokens), staticTokens)) {
    hits.push({
      file: relPath,
      line,
      kind: 'static-conflict',
      staticTokens: staticTokens.join(' '),
      conditional: '',
    });
  }
}

// Fail 2 (§3.1): merging the static tokens plus one conditional literal drops a static token.
function checkStaticVsConditional(
  classExpAst: unknown,
  staticTokens: string[],
  relPath: string,
  line: number,
  hits: Hit[],
): void {
  const lits: string[] = [];
  collectLiterals(classExpAst, lits);
  const seenTok = new Set<string>();
  for (const lit of lits) {
    for (const tok of tokensOf(lit)) {
      if (seenTok.has(tok)) continue;
      seenTok.add(tok);
      const mergedSet = new Set(mergeTokens([...staticTokens, tok]));
      if (staticTokens.some((g) => !mergedSet.has(g))) {
        hits.push({
          file: relPath,
          line,
          kind: 'static-vs-conditional',
          staticTokens: staticTokens.join(' '),
          conditional: tok,
        });
      }
    }
  }
}

function checkElement(node: ElementNode, relPath: string, hits: Hit[]): void {
  const { staticClass, classExpAst, line } = findClassAttrs(node);
  if (!staticClass) return;
  if (classExpAst && isCnRootCall(classExpAst)) return; // merges at runtime, §3.1

  const staticTokens = tokensOf(staticClass);
  checkStaticSelfConflict(staticTokens, relPath, line, hits);
  if (classExpAst) checkStaticVsConditional(classExpAst, staticTokens, relPath, line, hits);
}

type WalkNode = RootNode | TemplateChildNode | IfBranchNode;

// `v-if` chains hold their content under `branches[].children`; `v-for` and elements under `children`.
function walk(node: WalkNode, relPath: string, hits: Hit[]): void {
  switch (node.type) {
    case NodeTypes.ELEMENT:
      checkElement(node, relPath, hits);
      for (const child of node.children) walk(child, relPath, hits);
      break;
    case NodeTypes.ROOT:
    case NodeTypes.FOR:
    case NodeTypes.IF_BRANCH:
      for (const child of node.children) walk(child, relPath, hits);
      break;
    case NodeTypes.IF:
      for (const branch of node.branches) walk(branch, relPath, hits);
      break;
    default:
  }
}

function checkFile(absPath: string, hits: Hit[]): void {
  const relPath = relative(REPO_ROOT, absPath);
  const src = readFileSync(absPath, 'utf8');
  if (!src.includes('<template')) return;
  let descriptor: ReturnType<typeof parseSFC>['descriptor'];
  try {
    descriptor = parseSFC(src, { filename: relPath }).descriptor;
  } catch (e) {
    console.error(`check-class-conflicts: failed to parse ${relPath}: ${(e as Error).message}`);
    return;
  }
  const ast = descriptor.template?.ast;
  if (!ast) return;
  walk(ast, relPath, hits);
}

// --- Registration self-check ---

function themeTokenNames(cssPath: string, prefix: string): string[] {
  const src = readFileSync(join(REPO_ROOT, cssPath), 'utf8');
  const re = new RegExp(`--${prefix}-([a-z0-9-]+):`, 'g');
  const names: string[] = [];
  let m: RegExpExecArray | null;
  // biome-ignore lint/suspicious/noAssignInExpressions: standard regex-exec-loop idiom
  while ((m = re.exec(src))) {
    names.push(m[1]);
  }
  return names;
}

interface RegCase {
  group: string;
  // A default-scale value in the SAME merge group -- merging it with `own` must collapse to one
  // class (proves `own` sorts into the real `group` merge group, not "ungrouped, always kept").
  ambiguous: string;
  // A default-scale value that shares the SAME utility prefix but a DIFFERENT merge group -- only
  // `text` has this (text-red-500 is a colour, text-xs is a font-size; twMerge splits them into two
  // groups despite the shared `text-` prefix). Omitted for every other group: `p-`/`rounded-`/
  // `shadow-`/`animate-`/`leading-` have no same-prefix distinct-group split in Tailwind's own
  // config, so there is no meaningful "both survive" case to assert there.
  distinctBaseline?: string;
}

const REG_CASES: RegCase[] = [
  { group: 'text', ambiguous: 'text-xs', distinctBaseline: 'text-red-500' },
  { group: 'spacing', ambiguous: 'p-1' },
  { group: 'radius', ambiguous: 'rounded-md' },
  { group: 'shadow', ambiguous: 'shadow-md' },
  { group: 'animate', ambiguous: 'animate-spin' },
  { group: 'leading', ambiguous: 'leading-4' },
];

const UTILITY_PREFIX: Record<string, string> = {
  text: 'text',
  spacing: 'p',
  radius: 'rounded',
  shadow: 'shadow',
  animate: 'animate',
  leading: 'leading',
};

// Distinct family (e.g. text-red-500 vs text-X): both must survive.
function checkDistinctFamily(
  own: string,
  distinctBaseline: string,
  cssPath: string,
  hits: Hit[],
): void {
  const withBase = mergeTokens([distinctBaseline, own]);
  if (!withBase.includes(distinctBaseline) || !withBase.includes(own)) {
    hits.push({
      file: cssPath,
      line: 0,
      kind: 'registration',
      staticTokens: `${own} not correctly grouped -- lost against '${distinctBaseline}' (expected both to survive)`,
      conditional: '',
    });
  }
}

// Same family (e.g. text-xs vs text-X): exactly one must survive (the group is registered as a
// real merge group, so it conflicts with its own family's other members).
function checkSameFamily(
  own: string,
  group: string,
  ambiguous: string,
  cssPath: string,
  hits: Hit[],
): void {
  const withAmb = mergeTokens([ambiguous, own]);
  if (withAmb.length !== 1) {
    hits.push({
      file: cssPath,
      line: 0,
      kind: 'registration',
      staticTokens: `${own} not registered in the '${group}' merge group -- '${ambiguous} ${own}' should collapse to one class, got: ${withAmb.join(' ')}`,
      conditional: '',
    });
  }
}

function checkRegistration(cssPath: string, hits: Hit[]): void {
  for (const { group, ambiguous, distinctBaseline } of REG_CASES) {
    const names = themeTokenNames(cssPath, group);
    for (const name of names) {
      const own = `${UTILITY_PREFIX[group]}-${name}`;
      if (distinctBaseline) checkDistinctFamily(own, distinctBaseline, cssPath, hits);
      checkSameFamily(own, group, ambiguous, cssPath, hits);
    }
  }
}

function main(): void {
  const hits: Hit[] = [];
  for (const dir of SCAN_DIRS) {
    const files: string[] = [];
    listVueFiles(join(REPO_ROOT, dir), files);
    for (const f of files) checkFile(f, hits);
  }
  // P131 Part 1 §3.1 moved every --text-*/--radius-*/--shadow-*/--animate-*/--leading-* name out of
  // base.css into tailwind-core.css -- this self-check must follow, or it silently checks zero
  // names (a for-loop over an empty themeTokenNames() list, no error).
  checkRegistration('packages/theme/src/tailwind-core.css', hits);
  checkRegistration('packages/git-ui/src/theme/git.css', hits);

  if (hits.length === 0) {
    console.log('check-class-conflicts: no conflicts found.');
    return;
  }
  for (const h of hits) {
    if (h.kind === 'static-conflict') {
      console.error(
        `${h.file}:${h.line}  static-conflict  '${h.staticTokens}' merges to a smaller set on its own`,
      );
    } else if (h.kind === 'static-vs-conditional') {
      console.error(
        `${h.file}:${h.line}  static-vs-conditional  '${h.staticTokens}' vs '${h.conditional}'`,
      );
    } else {
      console.error(`${h.file}:${h.line}  registration  ${h.staticTokens}`);
    }
  }
  console.error(`check-class-conflicts: ${hits.length} hit(s) found.`);
  process.exit(1);
}

main();
