// Writes findings grouped, one cause a line.

import type { Finding } from './pairs';

export interface StateCount {
  state: string;
  nodes: number;
  values: number;
  differ: number;
}

export interface Report {
  findings: Finding[];
  states: StateCount[];
  /** States without a dump of a side. */
  missing: { state: string; side: string }[];
}

/** What the two sides of a finding are called. */
export type Labels = readonly [left: string, right: string];

const change = (finding: Finding, [left, right]: Labels): string =>
  typeof finding.left === 'number' && typeof finding.right === 'number'
    ? `${finding.right - finding.left > 0 ? '+' : ''}${Math.round((finding.right - finding.left) * 100) / 100}`
    : `${left} ${finding.left}, ${right} ${finding.right}`;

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

export function summary({ findings, states, missing }: Report): string {
  const nodes = states.reduce((sum, state) => sum + state.nodes, 0);
  const values = states.reduce((sum, state) => sum + state.values, 0);
  return `${states.length} states compared, ${nodes} paired nodes, ${values} values compared: ${findings.length} differ; ${missing.length} dumps missing`;
}

export function markdown(report: Report, labels: Labels): string {
  const { findings, states, missing } = report;
  const lines = ['# Look compare', '', summary(report), ''];
  if (missing.length > 0) {
    lines.push('## Missing dumps', '');
    for (const { state, side } of missing) lines.push(`- ${state}: no ${side} dump`);
    lines.push('');
  }
  lines.push('## Differences', '');
  lines.push('| count | test id | property | difference | texts | states |');
  lines.push('|---|---|---|---|---|---|');
  for (const found of group(findings, labels)) {
    lines.push(
      `| ${found.count} | ${found.head} | ${some(found.texts, cell)} | ${some(found.states, (s) => s)} |`,
    );
  }
  lines.push('', '## Measured per state', '');
  lines.push('| state | paired nodes | values | differ |');
  lines.push('|---|---|---|---|');
  for (const found of states) {
    lines.push(`| ${found.state} | ${found.nodes} | ${found.values} | ${found.differ} |`);
  }
  return `${lines.join('\n')}\n`;
}
