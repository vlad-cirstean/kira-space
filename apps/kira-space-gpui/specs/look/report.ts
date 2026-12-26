// Judges findings against the accepted list and writes them grouped, one cause a line.

import { ACCEPTED, type Accepted } from './accepted';
import type { Finding } from './pairs';

const matches = (row: Accepted, finding: Finding): boolean =>
  (row.state?.test(finding.state) ?? true) &&
  (row.testid?.test(finding.testid) ?? true) &&
  (row.under?.test(finding.under ?? '') ?? true) &&
  (row.text?.test(finding.text ?? '') ?? true) &&
  (row.web?.test(String(finding.web)) ?? true) &&
  (row.gpui?.test(String(finding.gpui)) ?? true) &&
  (row.within === undefined ||
    (typeof finding.web === 'number' &&
      typeof finding.gpui === 'number' &&
      Math.abs(finding.gpui - finding.web) <= row.within)) &&
  row.prop.test(finding.prop);

/** Mirrored rows' findings whose two sides differ in number, so a box one side lacks still fails. */
function unmirrored(findings: Finding[], rows: readonly Accepted[]): Set<Finding> {
  const out = new Set<Finding>();
  for (const row of rows.filter((candidate) => candidate.mirrored)) {
    const groups = Map.groupBy(
      findings.filter((finding) => matches(row, finding)),
      (finding) => `${finding.state}\n${finding.testid}`,
    );
    for (const group of groups.values()) {
      const onWeb = group.filter((finding) => finding.web === 'yes').length;
      if (onWeb * 2 !== group.length) for (const finding of group) out.add(finding);
    }
  }
  return out;
}

export interface Judged {
  failed: Finding[];
  accepted: { finding: Finding; row: Accepted }[];
  /** Rows that matched nothing, although a state they speak of was compared. */
  dead: Accepted[];
}

/** `full` says every state was compared: a row that names none is judged dead only then. */
export function judge(
  findings: Finding[],
  states: string[],
  full: boolean,
  rows: readonly Accepted[] = ACCEPTED,
): Judged {
  const used = new Set<Accepted>();
  const failed: Finding[] = [];
  const accepted: Judged['accepted'] = [];
  const lopsided = unmirrored(findings, rows);
  for (const finding of findings) {
    const [first, ...more] = rows.filter(
      (candidate) => matches(candidate, finding) && !(candidate.mirrored && lopsided.has(finding)),
    );
    if (!first) failed.push(finding);
    else {
      for (const row of [first, ...more]) used.add(row);
      accepted.push({ finding, row: first });
    }
  }
  const dead = rows.filter((row) => {
    if (used.has(row)) return false;
    const { state } = row;
    return state ? states.some((name) => state.test(name)) : full;
  });
  return { failed, accepted, dead };
}

export interface StateCount {
  state: string;
  nodes: number;
  values: number;
  differ: number;
  /** Painted web elements no test id names, and marks looked through. */
  unmeasured: string[];
}

export interface Report {
  judged: Judged;
  states: StateCount[];
  /** States without a dump of a side. */
  missing: { state: string; side: string }[];
  unsettled: string[];
}

/** What the two sides of a finding are called. */
export type Labels = readonly [left: string, right: string];

const change = (finding: Finding, [left, right]: Labels): string =>
  typeof finding.web === 'number' && typeof finding.gpui === 'number'
    ? `${finding.gpui - finding.web > 0 ? '+' : ''}${Math.round((finding.gpui - finding.web) * 100) / 100}`
    : `${left} ${finding.web}, ${right} ${finding.gpui}`;

const cell = (text: string): string =>
  text.replaceAll('\n', '\\n').replaceAll('|', '\\|').slice(0, 60);

function group(findings: Finding[], labels: Labels) {
  const groups = new Map<
    string,
    { head: string; count: number; states: Set<string>; texts: Set<string> }
  >();
  for (const finding of findings) {
    const head = `${finding.testid} | ${finding.prop} | ${cell(change(finding, labels))}`;
    const found = groups.get(head) ?? { head, count: 0, states: new Set(), texts: new Set() };
    found.count += 1;
    found.states.add(finding.state);
    if (finding.text !== undefined) found.texts.add(finding.text);
    groups.set(head, found);
  }
  return [...groups.values()].sort((a, b) => b.count - a.count || (a.head < b.head ? -1 : 1));
}

const some = (names: Set<string>, show: (name: string) => string): string => {
  const list = [...names];
  const more = list.length > 3 ? ` and ${list.length - 3} more` : '';
  return `${list.slice(0, 3).map(show).join(', ')}${more}`;
};

const tally = (names: string[]): [string, number][] => {
  const counts = new Map<string, number>();
  for (const name of names) counts.set(name, (counts.get(name) ?? 0) + 1);
  return [...counts].sort((a, b) => b[1] - a[1]);
};

export function summary({ judged, states, missing, unsettled }: Report): string {
  const nodes = states.reduce((sum, state) => sum + state.nodes, 0);
  const values = states.reduce((sum, state) => sum + state.values, 0);
  return `${states.length} states compared, ${nodes} paired nodes, ${values} values compared: ${judged.failed.length} differ, ${judged.accepted.length} accepted, ${judged.dead.length} dead accepted rows; ${missing.length} dumps missing, ${unsettled.length} unsettled`;
}

export function markdown(report: Report, labels: Labels = ['web', 'GPUI']): string {
  const { judged, states, missing, unsettled } = report;
  const lines = ['# Look compare', '', summary(report), ''];
  for (const row of judged.dead) lines.push(`Dead accepted row: ${row.prop} (${row.reason})`);
  if (missing.length > 0) {
    lines.push('## Missing dumps', '');
    for (const { state, side } of missing) lines.push(`- ${state}: no ${side} dump`);
    lines.push('');
  }
  if (unsettled.length > 0) lines.push(`Never at rest: ${unsettled.join(', ')}`, '');
  lines.push('## Differences', '');
  lines.push('| count | test id | property | difference | texts | states |');
  lines.push('|---|---|---|---|---|---|');
  for (const found of group(judged.failed, labels)) {
    lines.push(
      `| ${found.count} | ${found.head} | ${some(found.texts, cell)} | ${some(found.states, (s) => s)} |`,
    );
  }
  lines.push('', '## Measured per state', '');
  lines.push('| state | paired nodes | values | differ | unmeasured |');
  lines.push('|---|---|---|---|---|');
  for (const found of states) {
    lines.push(
      `| ${found.state} | ${found.nodes} | ${found.values} | ${found.differ} | ${found.unmeasured.length} |`,
    );
  }
  lines.push('', '## Painted, not measured', '');
  lines.push('| count | element (what) |', '|---|---|');
  for (const [name, count] of tally(states.flatMap((state) => state.unmeasured))) {
    lines.push(`| ${count} | ${cell(name)} |`);
  }
  return `${lines.join('\n')}\n`;
}
