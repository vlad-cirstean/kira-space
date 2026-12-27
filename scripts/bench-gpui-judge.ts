// Medians of the lines `kira-bench` printed, judged against the limits. Exit 1 over a limit.
import { readFileSync } from 'node:fs';

interface Figure {
  subject: string;
  case: string;
  metric: string;
  value: number;
}

interface Limits {
  /** A limit without a `case` holds for every case of its subject and metric. */
  max: { subject: string; case?: string; metric: string; max: number }[];
  /** Two cases whose figures must be within `within` of each other. */
  same: { subject: string; metric: string; cases: [string, string]; within: number }[];
}

const [linesPath, limitsPath] = process.argv.slice(2);
if (!linesPath || !limitsPath) {
  console.error('usage: judge.ts <lines.jsonl> <limits.json>');
  process.exit(2);
}

const runs = new Map<string, number[]>();
const figures: Figure[] = [];
for (const line of readFileSync(linesPath, 'utf8').split('\n')) {
  if (!line.startsWith('{')) continue;
  const figure = JSON.parse(line) as Figure;
  const key = JSON.stringify([figure.subject, figure.case, figure.metric]);
  const seen = runs.get(key);
  if (seen) seen.push(figure.value);
  else {
    runs.set(key, [figure.value]);
    figures.push(figure);
  }
}
if (figures.length === 0) {
  console.error('no figures to judge');
  process.exit(1);
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] as number;
}

const medians = figures.map((f) => ({
  ...f,
  value: median(runs.get(JSON.stringify([f.subject, f.case, f.metric])) as number[]),
}));
for (const f of medians) console.log(`${f.subject} | ${f.case} | ${f.metric} | ${f.value}`);

const limits = JSON.parse(readFileSync(limitsPath, 'utf8')) as Limits;
const ran = new Set(medians.map((f) => f.subject));
const found = (subject: string, metric: string, name?: string) =>
  medians.filter(
    (f) => f.subject === subject && f.metric === metric && (name === undefined || f.case === name),
  );
const over: string[] = [];

for (const limit of limits.max) {
  if (!ran.has(limit.subject)) continue;
  const hit = found(limit.subject, limit.metric, limit.case);
  // A renamed case must not leave its limit silently unused.
  if (hit.length === 0)
    over.push(`no figure for ${limit.subject} ${limit.case ?? ''} ${limit.metric}`);
  for (const f of hit) {
    if (!(f.value <= limit.max))
      over.push(`${f.subject} ${f.case} ${f.metric}: ${f.value} over ${limit.max}`);
  }
}
for (const rule of limits.same) {
  if (!ran.has(rule.subject)) continue;
  const [a, b] = rule.cases.map((name) => found(rule.subject, rule.metric, name)[0]);
  if (!a || !b) over.push(`no figures to compare for ${rule.subject} ${rule.cases.join(' / ')}`);
  else if (!(Math.abs(a.value - b.value) <= rule.within)) {
    over.push(
      `${rule.subject} ${rule.metric}: ${a.value} (${a.case}) and ${b.value} (${b.case}) differ by over ${rule.within}`,
    );
  }
}

if (over.length > 0) {
  console.error(`\nover the limits:\n${over.join('\n')}`);
  process.exit(1);
}
console.log('\nwithin the limits');
