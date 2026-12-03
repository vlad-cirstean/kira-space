// Every dialect's keywords and type names, uppercased (house style); Monaco's suggest matcher case-folds, so `sel`
// still matches `SELECT`.
import { keywordsFor, typesFor } from '@shared/domain/sqlKeywords';
import type { EditorCompletion, EditorCompletionSource } from '../../editor/completion';
import type { SqlDialect } from '../shared/sqlIdent';

const optionsCache = new Map<SqlDialect, readonly EditorCompletion[]>();

function buildOptions(dialect: SqlDialect): readonly EditorCompletion[] {
  const keywordOptions = [...keywordsFor(dialect)].map(
    (w): EditorCompletion => ({ label: w.toUpperCase(), type: 'keyword' }),
  );
  const typeOptions = [...typesFor(dialect)].map(
    (w): EditorCompletion => ({ label: w.toUpperCase(), type: 'keyword' }),
  );
  // Keyword and type names collide (`array`, `json`): dedupe by label, keyword wins (both render as `type:
  // 'keyword'`).
  const byLabel = new Map<string, EditorCompletion>();
  for (const opt of [...keywordOptions, ...typeOptions]) {
    if (!byLabel.has(opt.label)) byLabel.set(opt.label, opt);
  }
  return [...byLabel.values()];
}

function optionsFor(dialect: SqlDialect): readonly EditorCompletion[] {
  let cached = optionsCache.get(dialect);
  if (!cached) {
    cached = buildOptions(dialect);
    optionsCache.set(dialect, cached);
  }
  return cached;
}

const WORD_RE = /[A-Za-z_][\w$]*$/;

/** Fires at a bare-word position; an untyped bare cursor must not pop this up on every trigger character. */
export function sqlKeywordCompletionSource(dialect: SqlDialect): EditorCompletionSource {
  const options = optionsFor(dialect);
  return ({ doc, offset, explicit }) => {
    const before = doc.slice(0, offset);
    const match = WORD_RE.exec(before);
    const from = match ? offset - match[0].length : offset;
    if (from === offset && !explicit) return null;
    return { from, options };
  };
}
