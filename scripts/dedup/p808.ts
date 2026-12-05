#!/usr/bin/env bun
/**
 * orchestration helpers.
 *   bun scripts/dedup/p808.ts --plan b                        10 mapper units (one per calibration
 * slice)
 *   bun scripts/dedup/p808.ts --plan a-runs [--arms base,map]  planner units per case and arm
 *   bun scripts/dedup/p808.ts --check <unit>                  validate a unit's output file(s)
 *   bun scripts/dedup/p808.ts --report [--runbook]            render the chapter results file
 * The report applies the section 5 thresholds and the section 6 decision in code.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { PLANS_DIR, ROOT, readJson, STREAMS } from './config';
import { disagreeing } from './fscore';
import { p808, readUnits, rel, upsertUnits, writeText } from './p808common';
import { renderReport } from './p808report';
import { checkUnitFile } from './p808validate';
import { loadCases } from './replay';
import { loadTree, validateUnit } from './validate';

function planB(): number {
  const t = loadTree(ROOT);
  const slices = t.manifest.slices.filter((s) => s.calibration);
  upsertUnits(
    'b',
    slices.map((s) => ({ unit: `b:${s.id}`, paths: [rel('b', `${s.id}.jsonl`)], model: 'sonnet' })),
  );
  console.log(`p808: ${slices.length} b units`);
  return 0;
}

function planRuns(arms: string[]): number {
  const cases = loadCases().filter((c) => existsSync(p808('a', 'cards', `${c.case}.md`)));
  for (const arm of arms) {
    const exp = arm === 'stub' ? 'a3' : 'a';
    upsertUnits(
      exp,
      cases.map((c) => ({
        unit: `${exp}:${c.case}:${arm}`,
        paths: [rel('a', 'runs', `${c.case}.${arm}.json`)],
        model: 'opus',
        step: 'arun',
        stream: STREAMS[loadCases().findIndex((x) => x.case === c.case) % STREAMS.length],
      })),
    );
  }
  console.log(`p808: ${cases.length} cases x ${arms.join(', ')}`);
  return 0;
}

function check(unit: string): number {
  const u = readUnits().find((x) => x.unit === unit);
  if (!u) {
    console.error(`p808: unknown unit ${unit}`);
    return 2;
  }
  const [kind, name, third] = unit.split(':');
  let problems: string[] = [];
  const path = join(ROOT, u.paths[0]);
  if (kind === 'b') {
    problems = validateUnit(loadTree(ROOT), name, { path, model: 'sonnet' });
  } else if (kind === 'f') {
    const sample = readJson<{ batches: { batch: string; candidates: string[] }[] }>(
      p808('f', 'sample.json'),
    );
    const ids = sample.batches.find((b) => b.batch === name)?.candidates ?? [];
    problems = third
      ? checkUnitFile('frefute', path, disagreeing(name, readJson(p808('f', 'sample.json'))))
      : checkUnitFile('f', path, ids);
  } else if (kind === 'd') {
    const rewrite = name.endsWith('r');
    const { targets } = readJson<{ targets: { handle: string }[] }>(p808('d', 'targets.json'));
    const rejected = rewrite
      ? readJson<{ rejected: { handle: string }[] }>(p808('d', 'rejects.json')).rejected.map(
          (r) => r.handle,
        )
      : [];
    const ids = targets
      .map((t) => t.handle)
      .filter(
        (h) =>
          h.startsWith(`${rewrite ? name.slice(0, -1) : name}-`) &&
          (!rewrite || rejected.includes(h)),
      );
    problems = checkUnitFile('d', path, ids);
  } else if (kind === 'e') {
    const want = readJson<{ id: string }[]>(p808('e', 'refresh-sample.json')).map((x) => x.id);
    const have = existsSync(path)
      ? readFileSync(path, 'utf8')
          .split('\n')
          .filter(Boolean)
          .map((l) => (JSON.parse(l) as { id: string }).id)
      : [];
    problems = want.filter((id) => !have.includes(id)).map((id) => `missing record ${id}`);
  } else if (/^author/.test(name ?? '')) {
    problems = checkUnitFile('case', path);
  } else if (/^judge/.test(name ?? '')) {
    problems = checkUnitFile('judge', path);
  } else {
    problems = checkUnitFile('arun', path);
  }
  for (const p of problems) console.error(`p808: ${unit}: ${p}`);
  console.log(`p808: ${unit} ${problems.length === 0 ? 'ok' : `${problems.length} problem(s)`}`);
  return problems.length > 0 ? 1 : 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      plan: { type: 'string' },
      arms: { type: 'string', default: 'base,map' },
      check: { type: 'string' },
      report: { type: 'boolean', default: false },
      runbook: { type: 'boolean', default: false },
    },
  });
  if (o.plan === 'b') return planB();
  if (o.plan === 'a-runs') return planRuns(o.arms.split(','));
  if (o.check) return check(o.check);
  if (o.report) {
    writeText(join(PLANS_DIR, 'P808-results.md'), renderReport(o.runbook));
    console.log('p808: wrote docs/v0.3.30/plans/P808-results.md');
    return 0;
  }
  console.error('usage: p808.ts --plan b|a-runs | --check <unit> | --report [--runbook]');
  return 2;
}

if (import.meta.main) process.exit(main());
