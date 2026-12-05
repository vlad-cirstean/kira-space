#!/usr/bin/env bun
/**
 * Renders self-contained agent prompts of units into <runs>/prompts/<unit>.md.
 *   bun scripts/dedup/p808prompt.ts <unit>... [--note <text>]
 *   bun scripts/dedup/p808prompt.ts --exp <x>            every unit of an experiment
 * Prints one JSON line per unit: { unit, model, prompt, out } (`out` is the file the agent writes).
 * `--note` appends a retry note (validator output or parse error) to the prompt.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, ROOT, readJson, TOOL_DIR } from './config';
import type { Target } from './dquery';
import { type Label, labelsOf, positions } from './fscore';
import type { LedgerEntry } from './ledger';
import {
  BASE_TREE,
  CASES,
  type P808Unit,
  p808,
  promptTemplate,
  RUNS,
  readUnits,
  render,
  writeText,
} from './p808common';
import { loadCases } from './replay';
import { schemaSummary } from './schema';
import { loadTree } from './validate';

type Parts = { vars: Record<string, string>; tpl: string; extra?: string };

const abs = (rel: string): string => resolve(ROOT, rel);

/** Text of a markdown section from `## <title>` to the next `## ` heading, heading excluded. */
function section(text: string, title: string): string {
  const re = new RegExp(`^## ${title}\\n([\\s\\S]*?)(?=^## |$(?![\\s\\S]))`, 'm');
  return (re.exec(text)?.[1] ?? '').trim();
}

/** Today's reuse rules, verbatim: the library bullet of the working agreement, CLAUDE.md
 * CodeGraph. */
export function reuseRules(): string {
  const wa = readFileSync(join(ROOT, 'docs', 'WORKING_AGREEMENT.md'), 'utf8');
  const lib = section(wa, 'Code and dependencies')
    .split('\n- ')
    .map((b, i) => (i === 0 ? b.replace(/^- /, '') : b))
    .filter((b) => /^Reach for an existing/.test(b))[0];
  const cg = section(readFileSync(join(ROOT, 'CLAUDE.md'), 'utf8'), 'CodeGraph');
  return `From the working agreement:\n\n- ${lib.trim()}\n\nFrom the repository's CLAUDE.md, section "CodeGraph":\n\n${cg}`;
}

const range = (m: { file: string; line: number; end: number }) => `${m.file}:${m.line}-${m.end}`;

function renderF(u: P808Unit): Parts {
  const [, batch, refute] = u.unit.split(':');
  const sample = readJson<{ batches: { batch: string; candidates: string[] }[] }>(
    p808('f', 'sample.json'),
  );
  const ids = sample.batches.find((b) => b.batch === batch)?.candidates ?? [];
  const cands = new Map(loadCandidates().map((c) => [c.id, c]));
  if (!refute) {
    const adj = readFileSync(join(TOOL_DIR, 'prompts', 'adjudicate.md'), 'utf8');
    const text = ids
      .map((id) => {
        const c = cands.get(id);
        return [
          `### ${id}`,
          `type: ${c?.type}; sources: ${c?.sources.join(', ')}`,
          ...(c?.members ?? []).map((m) => `- ${m.id} (${range(m)})`),
        ].join('\n');
      })
      .join('\n\n');
    return {
      tpl: 'p808-label.md',
      vars: {
        batch,
        outPath: abs(u.paths[0]),
        baseTree: BASE_TREE,
        candidates: text,
        rules: `${section(adj, 'Rules of decision')}\n\nDecisions: merge, merge-partial, keep, delete, use-library, not-duplicate.`,
      },
    };
  }
  const sampleStrata = readJson<{ strata: Record<string, string> }>(
    p808('f', 'sample.json'),
  ).strata;
  const ledger = new Map(
    readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries.map((e) => [
      e.candidate,
      e,
    ]),
  );
  const labels = new Map<string, Label>(labelsOf(batch).map((l) => [l.candidate, l]));
  const blocks: string[] = [];
  for (const id of ids) {
    const label = labels.get(id);
    const cand = cands.get(id);
    const entry = ledger.get(id);
    if (!label || !cand || !entry || label.actionable === (sampleStrata[id] === 'confirmed'))
      continue;
    const p = positions(batch, id, entry, cand, label, sampleStrata[id] === 'confirmed');
    for (const side of ['X', 'Y'] as const)
      blocks.push(
        [
          `### ${id} position ${side}`,
          `decision: ${p[side].decision}; actionable: ${p[side].actionable}`,
          `reason: ${p[side].reason}`,
          'evidence:',
          ...p[side].evidence.map((e) => `- ${e}`),
        ].join('\n'),
      );
  }
  return {
    tpl: 'p808-refute2.md',
    vars: { batch, outPath: abs(u.paths[0]), baseTree: BASE_TREE, positions: blocks.join('\n\n') },
  };
}

function renderD(u: P808Unit): Parts {
  const batch = u.unit.slice(2);
  const rewrite = batch.endsWith('r');
  const name = rewrite ? batch.slice(0, -1) : batch;
  const { targets } = readJson<{ targets: Target[] }>(p808('d', 'targets.json'));
  let list = targets.filter((t) => t.handle.startsWith(`${name}-`));
  if (rewrite) {
    const rejected = new Set(
      readJson<{ rejected: { handle: string }[] }>(p808('d', 'rejects.json')).rejected.map(
        (r) => r.handle,
      ),
    );
    list = list.filter((t) => rejected.has(t.handle));
  }
  return {
    tpl: 'p808-query.md',
    vars: {
      batch,
      outPath: abs(u.paths[0]),
      baseTree: BASE_TREE,
      rewrite: rewrite
        ? '- These targets come back because a first attempt named the seed, its file, or equalled its name. Write both queries again.\n'
        : '',
      targets: list.map((t) => `- ${t.handle}: seed ${range(t.seed)}`).join('\n'),
    },
  };
}

function renderB(u: P808Unit): Parts {
  const slice = u.unit.slice(2);
  const t = loadTree(ROOT);
  const s = t.manifest.slices.find((x) => x.id === slice);
  if (!s) throw new Error(`unknown slice ${slice}`);
  const vars = {
    slice,
    model: 'sonnet',
    outPath: abs(u.paths[0]),
    streamTree: ROOT,
    baseTree: BASE_TREE,
    base: t.manifest.base,
    files: s.files.map((f) => `  - ${f}`).join('\n'),
    skeletonPath: dataPath(ROOT, 'skeleton', `${slice}.json`),
    vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
    schema: schemaSummary(),
    trailers: '',
  };
  const tpl = s.pass === 'test' ? 'map-test.md' : 'map-prod.md';
  return { vars, tpl, extra: render(promptTemplate('p808-recall.md'), vars) };
}

function renderCase(u: P808Unit): Parts {
  const batch = u.unit.slice(2);
  const rewrite = batch.endsWith('r');
  const idx = Number.parseInt(batch.replace(/\D/g, ''), 10);
  const cases = loadCases();
  const list = cases
    .slice((idx - 1) * 6, idx * 6)
    .filter((c) => !rewrite || !existsSync(p808('a', 'cards', `${c.case}.md`)));
  return {
    tpl: 'p808-case.md',
    vars: {
      batch,
      outPath: abs(u.paths[0]),
      baseTree: BASE_TREE,
      casesDir: CASES,
      rewrite: rewrite
        ? '- A first attempt for these cases named a symbol or file or ran over 80 words. Write them again.\n'
        : '',
      cases: list
        .map(
          (c) =>
            `- ${c.case}: code \`${join(CASES, c.case, 'b-code.txt')}\`, intro diff \`${join(CASES, c.case, 'b-intro.diff')}\``,
        )
        .join('\n'),
    },
  };
}

function renderPlanner(u: P808Unit): Parts {
  const [, caseId, arm] = u.unit.split(':');
  const worktree = join(RUNS, '..', `p808-case-${u.stream.toLowerCase()}`);
  const dir = join(CASES, caseId);
  const index =
    arm === 'base'
      ? ''
      : `- A ranked index of this checkout's code units exists. Query it with\n  \`bun ${join(ROOT, 'scripts/dedup/find.ts')} --index ${join(dir, 'index', arm)} <words...>\`\n  It prints the ten best matches as \`file:line name\`, with a short description when it has one.\n`;
  return {
    tpl: 'p808-planner.md',
    vars: {
      case: caseId,
      card: readFileSync(p808('a', 'cards', `${caseId}.md`), 'utf8'),
      rules: reuseRules(),
      worktree,
      primitives: join(dir, 'primitives.txt'),
      index,
      planPath: join(RUNS, `${caseId}.${arm}.md`),
    },
  };
}

const OVERLAY = [
  '- Recall-first: when unsure whether a symbol is generic, mark it `generic: true`.',
  '- Read every `Test*` body in full before labelling it.',
  '',
].join('\n');

function renderRefresh(u: P808Unit): Parts {
  const model = u.unit.split('-')[1];
  const sample = readJson<{ id: string; file: string; line: number; end: number }[]>(
    p808('e', 'refresh-sample.json'),
  );
  return {
    tpl: 'p808-refresh.md',
    vars: {
      model,
      outPath: abs(u.paths[0]),
      baseTree: BASE_TREE,
      rulesFile: `${join(TOOL_DIR, 'prompts', 'map-prod.md')} (map-test.md in the same directory for units in test files)`,
      vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
      overlay: model === 'sonnet' ? OVERLAY : '',
      schema: schemaSummary(),
      units: sample.map((s) => `- ${s.id} (${s.file}:${s.line}-${s.end})`).join('\n'),
    },
  };
}

function renderJudge(u: P808Unit): Parts {
  const batch = `J${u.unit.replace(/\D/g, '')}`;
  return {
    tpl: 'p808-judge.md',
    vars: { batch, outPath: abs(u.paths[0]), inputPath: join(RUNS, 'judge', `${batch}.json`) },
  };
}

const RENDERERS: [RegExp, (u: P808Unit) => Parts, string][] = [
  [/^f:/, renderF, 'opus'],
  [/^e:refresh-/, renderRefresh, 'sonnet'],
  [/^d:/, renderD, 'sonnet'],
  [/^b:/, renderB, 'sonnet'],
  [/^a:author/, renderCase, 'sonnet'],
  [/^a:judge/, renderJudge, 'opus'],
  [/^a3?:[AN]\d+:/, renderPlanner, 'opus'],
];

/** Prompt text, model and output path of a unit. */
export function renderUnit(
  u: P808Unit,
  note?: string,
): { prompt: string; out: string; model: string } {
  const hit = RENDERERS.find(([re]) => re.test(u.unit));
  if (!hit) throw new Error(`no prompt for unit ${u.unit}`);
  const parts = hit[1](u);
  const body = render(promptTemplate(parts.tpl), parts.vars)
    // Agents write files only; the orchestrator commits.
    .replace(/^\d+\. Commit only your file:\n[\s\S]*?--no-verify`\.\n/gm, '')
    .replace(/^.*git -C \S+ add .* commit .*$\n?/gm, '')
    .replace(
      /validate\.ts --unit (\w+) --tree/g,
      (_m, slice) =>
        `validate.ts --unit ${slice} --path ${parts.vars.outPath} --model sonnet --tree`,
    );
  const retry = note ? `\n\n## Retry\n\nThe previous attempt failed:\n\n${note}\n` : '';
  return {
    prompt: `${body}${parts.extra ?? ''}${retry}`,
    out: parts.vars.outPath ?? parts.vars.planPath,
    model: u.model ?? hit[2],
  };
}

function main(): number {
  const { values: o, positionals } = parseArgs({
    options: { exp: { type: 'string' }, note: { type: 'string' } },
    allowPositionals: true,
  });
  const units = readUnits().filter(
    (u) => positionals.includes(u.unit) || (o.exp && u.exp === o.exp),
  );
  if (units.length === 0) {
    console.error('p808prompt: no matching unit in units.json');
    return 2;
  }
  for (const u of units) {
    const r = renderUnit(u, o.note);
    const prompt = join(RUNS, 'prompts', `${u.unit.replaceAll(':', '_')}.md`);
    writeText(prompt, r.prompt);
    console.log(JSON.stringify({ unit: u.unit, model: r.model, prompt, out: r.out }));
  }
  return 0;
}

if (import.meta.main) process.exit(main());
