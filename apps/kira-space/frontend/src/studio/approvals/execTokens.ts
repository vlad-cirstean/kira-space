import type { ExecToken } from '@shared/domain/dbmcp';

// The SQL, JSON and URL cards paint with the same theme syntax tokens.
const TOKEN_CLASS: Record<Exclude<ExecToken['kind'], 'body'>, string> = {
  bin: 'font-semibold text-fg',
  verb: 'font-semibold text-syntax-keyword',
  arg: 'text-fg',
  path: 'text-syntax-function',
  flag: 'text-syntax-property',
  value: 'text-syntax-string',
  var: 'text-var-resolved',
  masked: 'text-muted-foreground',
  sep: 'text-syntax-meta',
  cmd: 'text-fg',
  number: 'text-syntax-number',
};

/** Theme class of one token. */
export const tokenClass = (tk: ExecToken): string =>
  tk.kind === 'body' ? 'whitespace-pre-wrap text-syntax-string' : TOKEN_CLASS[tk.kind];

/** The raw view's lines: a new line starts at each token the backend marked `wrap`. */
export function rawLines(tokens: readonly ExecToken[]): ExecToken[][] {
  const lines: ExecToken[][] = [];
  for (const tk of tokens) {
    const last = lines[lines.length - 1];
    if (tk.wrap || last === undefined) lines.push([tk]);
    else last.push(tk);
  }
  return lines;
}
