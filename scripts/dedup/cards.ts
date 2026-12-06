/**
 * Lean cards for the map runner: one short, deterministic text block per unit, never committed.
 * `#<n> <path>:<line>-<end> <kind> <name>`, signature, doc first sentence, first 8 body lines, top
 * 5 callees (CodeGraph `calls`), body hash. About 130 tokens per card.
 */
import type { Database } from 'bun:sqlite';
import { indexedFiles, oneLine, unitInfos } from './capindex';

export interface CardUnit {
  /** Row key `file#symbol~n` (index rows) or skeleton id (reference slices). */
  key: string;
  file: string;
  line: number;
  end: number;
  kind: string;
  name: string;
  hash: string;
}

export interface CardSource {
  lines: (file: string) => string[];
  db: Database;
}

const BODY_LINES = 8;
const CALLEES = 5;
const LINE_CHARS = 160;

interface NodeRow {
  id: string;
  signature: string | null;
  docstring: string | null;
}

export function cardText(n: number, u: CardUnit, src: CardSource): string {
  const node = src.db
    .query(
      'select id, signature, docstring from nodes where file_path = ? and name = ? and start_line = ? limit 1',
    )
    .get(u.file, u.name, u.line) as NodeRow | null;
  const callees = node
    ? (
        src.db
          .query(
            "select distinct n.name from edges e join nodes n on n.id = e.target where e.source = ? and e.kind = 'calls' limit ?",
          )
          .all(node.id, CALLEES) as { name: string }[]
      ).map((r) => r.name)
    : [];
  const body = src
    .lines(u.file)
    .slice(u.line - 1, Math.min(u.end, u.line - 1 + BODY_LINES))
    .map((l) => l.trimEnd().slice(0, LINE_CHARS));
  const doc = node?.docstring
    ? oneLine(node.docstring.replace(/^\s*(\/\*\*?|\*|\/\/+)\s?/gm, ''))
    : '';
  return [
    `#${n} ${u.file}:${u.line}-${u.end} ${u.kind} ${u.name}`,
    node?.signature ? `sig: ${oneLine(node.signature)}` : '',
    doc ? `doc: ${doc.split(/(?<=\.)\s/)[0]}` : '',
    ...body,
    callees.length > 0 ? `calls: ${callees.join(', ')}` : '',
    `hash: ${u.hash}`,
  ]
    .filter(Boolean)
    .join('\n');
}

export const renderCards = (units: readonly CardUnit[], src: CardSource): string =>
  `${units.map((u, i) => cardText(i + 1, u, src)).join('\n\n')}\n`;

/** Card units of index row keys: the n-th same-named unit of the file, as it is on disk now. */
export function resolveKeys(
  keys: readonly string[],
  db: Database,
  lines: (file: string) => string[],
): (CardUnit | null)[] {
  const indexed = indexedFiles(db);
  const perFile = new Map<string, ReturnType<typeof unitInfos>>();
  return keys.map((key) => {
    const hash = key.indexOf('#');
    const tilde = key.lastIndexOf('~');
    const file = key.slice(0, hash);
    const name = key.slice(hash + 1, tilde);
    const n = Number(key.slice(tilde + 1));
    if (!perFile.has(file)) perFile.set(file, unitInfos(file, lines(file), db, indexed));
    const u = perFile.get(file)?.filter((x) => x.name === name)[n - 1];
    return u ? { key, file, line: u.line, end: u.end, kind: u.kind, name, hash: u.hash } : null;
  });
}
