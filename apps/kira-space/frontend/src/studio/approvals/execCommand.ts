import type { ExecToken } from '@shared/domain/dbmcp';

type Role = NonNullable<ExecToken['role']>;

/** One flag occurrence: its tokens (flag, value parts, quote marks) and the note on the flag. */
export interface FlagGroup {
  role: Role;
  group: number;
  tokens: ExecToken[];
  note: string;
}

const ROLE_ORDER: Role[] = ['target', 'behaviour', 'output'];

/**
 * Splits a command into the head line (binary, verb words, positionals), one group per flag grouped by
 * role (stable inside a role, so argv order holds; a redirect is an output group last), and the tail line
 * (`--`, inner command).
 */
export function commandLines(tokens: readonly ExecToken[]): {
  head: ExecToken[];
  groups: FlagGroup[];
  tail: ExecToken[];
} {
  const head = tokens.filter((tk) => tk.part === 'head');
  const tail = tokens.filter((tk) => tk.part === 'tail');
  const byGroup = new Map<number, FlagGroup>();
  for (const tk of tokens) {
    if (tk.part !== 'flag' && tk.part !== 'out') continue;
    let g = byGroup.get(tk.group);
    if (!g) {
      g = { role: tk.role ?? 'behaviour', group: tk.group, tokens: [], note: '' };
      byGroup.set(tk.group, g);
    }
    g.tokens.push(tk);
    if (tk.note) g.note = tk.note;
  }
  const groups = [...byGroup.values()].sort(
    (a, b) => ROLE_ORDER.indexOf(a.role) - ROLE_ORDER.indexOf(b.role),
  );
  return { head, groups, tail };
}
