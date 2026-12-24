// Judges findings against the accepted list and writes them grouped, one cause a line.

import { ACCEPTED, type Accepted } from './accepted';
import type { Finding } from './diff';

const matches = (row: Accepted, finding: Finding): boolean =>
  (row.state?.test(finding.state) ?? true) &&
  (row.testid?.test(finding.testid) ?? true) &&
  (row.text?.test(finding.text ?? '') ?? true) &&
  (row.web?.test(String(finding.web)) ?? true) &&
  row.prop.test(finding.prop);

export interface Judged {
  failed: Finding[];
  accepted: { finding: Finding; row: Accepted }[];
  /** Rows that matched nothing, although a state they speak of was compared. */
  dead: Accepted[];
}

export function judge(findings: Finding[], states: string[], rows = ACCEPTED): Judged {
  const used = new Set<Accepted>();
  const failed: Finding[] = [];
  const accepted: Judged['accepted'] = [];
  for (const finding of findings) {
    const row = rows.find((candidate) => matches(candidate, finding));
    if (!row) failed.push(finding);
    else {
      used.add(row);
      accepted.push({ finding, row });
    }
  }
  const dead = rows.filter(
    (row) => !used.has(row) && states.some((state) => row.state?.test(state) ?? true),
  );
  return { failed, accepted, dead };
}

const difference = (finding: Finding): string =>
  typeof finding.web === 'number' && typeof finding.gpui === 'number'
    ? `${finding.gpui - finding.web > 0 ? '+' : ''}${Math.round((finding.gpui - finding.web) * 100) / 100}`
    : `web ${finding.web}, GPUI ${finding.gpui}`;

function group(findings: Finding[]) {
  const groups = new Map<string, { head: string; count: number; states: Set<string> }>();
  for (const finding of findings) {
    const head = `${finding.testid} | ${finding.prop} | ${difference(finding)}`;
    const found = groups.get(head) ?? { head, count: 0, states: new Set<string>() };
    found.count += 1;
    found.states.add(finding.state);
    groups.set(head, found);
  }
  return [...groups.values()].sort((a, b) => b.count - a.count || a.head.localeCompare(b.head));
}

export function markdown(judged: Judged, states: string[]): string {
  const counts = `${states.length} states, ${judged.failed.length} values differ, ${judged.accepted.length} accepted, ${judged.dead.length} dead accepted rows`;
  const lines = [`# Look compare`, '', counts, ''];
  for (const row of judged.dead) lines.push(`Dead accepted row: ${row.prop} (${row.reason})`);
  lines.push('| count | test id | property | difference | states |', '|---|---|---|---|---|');
  for (const found of group(judged.failed)) {
    const shown = [...found.states].slice(0, 3).join(', ');
    const more = found.states.size > 3 ? ` and ${found.states.size - 3} more` : '';
    lines.push(`| ${found.count} | ${found.head} | ${shown}${more} |`);
  }
  return `${lines.join('\n')}\n`;
}
