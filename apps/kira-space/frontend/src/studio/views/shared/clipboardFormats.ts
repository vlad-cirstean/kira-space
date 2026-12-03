// Clipboard formatting for grid row copy and paste. A row is captured as its *display* column order
// plus effective (possibly-staged) values, never the raw page/decode cache, so a copy matches the screen.
import { quoteIdent, quoteLiteral, type SqlDialect } from './sqlIdent';

export interface RowSnapshot {
  columns: string[];
  values: Record<string, string | null>;
  // Which `values` came from an engine-truncated (64 KiB) cell, so a format generating runnable output
  // (`rowsToInsert`) can refuse the prefix. Optional.
  truncated?: ReadonlySet<string>;
  // Columns whose engine type is binary: their text is the `0x<hex>` display form, which no engine
  // reads back from a quoted string literal as the same bytes, so an INSERT spells them per dialect.
  binary?: ReadonlySet<string>;
}

// A cell is untrusted database content. A value starting with `= + - @` TAB or CR is evaluated as a
// formula when pasted into Excel/LibreOffice/Sheets (CWE-1236); a leading single quote is the
// standard mitigation. Applied before any other quoting so it survives a format's quote-doubling.
function neutralizeFormulaPrefix(value: string): string {
  return /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
}

// TSV has no native quoting but spreadsheet clipboard TSV does: wrap a field with an embedded tab, quote or newline
// in double quotes with `"` doubled, or it shifts columns on paste back. No `neutralizeFormulaPrefix`: plain Copy is
// not a spreadsheet export (it wrote `'-5` for `-5`). Exported for single-cell copies.
export function tsvField(value: string): string {
  if (/["\t\n\r]/.test(value)) return `"${value.replace(/"/g, '""')}"`;
  return value;
}

export function rowsToTsv(rows: RowSnapshot[]): string {
  return rows.map((r) => r.columns.map((c) => tsvField(r.values[c] ?? '')).join('\t')).join('\n');
}

// A console result repeats column names (`SELECT a.id, b.id`); `values` is name-keyed, so a repeat overwrote the
// earlier entry. Occurrences past the first get `_2`, `_3` (skipping collisions) at the snapshot boundary so the row
// formatters stay name-keyed.
export function disambiguateNames(names: readonly string[]): string[] {
  const used = new Set<string>();
  const seenCount = new Map<string, number>();
  return names.map((name) => {
    let count = (seenCount.get(name) ?? 0) + 1;
    seenCount.set(name, count);
    let candidate = count === 1 ? name : `${name}_${count}`;
    while (used.has(candidate)) {
      count++;
      seenCount.set(name, count);
      candidate = `${name}_${count}`;
    }
    used.add(candidate);
    return candidate;
  });
}

interface CellText {
  text: string;
  isNull: boolean;
}

// Cell/range/column copy reads the same displayed values as row copy. `cellAt` is the grid's `displayCell`; `rows` is
// an explicit, possibly non-contiguous list so a filtered grid passes only visible rows.
export function columnsToTsv(
  rows: readonly number[],
  cols: readonly number[],
  cellAt: (row: number, col: number) => CellText,
): string {
  const lines: string[] = [];
  for (const r of rows) {
    lines.push(
      cols
        .map((c) => {
          const dc = cellAt(r, c);
          return dc.isNull ? '' : tsvField(dc.text);
        })
        .join('\t'),
    );
  }
  return lines.join('\n');
}

function csvField(value: string): string {
  const guarded = neutralizeFormulaPrefix(value);
  if (/[",\n\r]/.test(guarded)) return `"${guarded.replace(/"/g, '""')}"`;
  return guarded;
}

export function rowsToCsv(rows: RowSnapshot[]): string {
  return rows.map((r) => r.columns.map((c) => csvField(r.values[c] ?? '')).join(',')).join('\r\n');
}

export function rowsToJson(rows: RowSnapshot[]): string {
  return JSON.stringify(
    rows.map((r) => Object.fromEntries(r.columns.map((c) => [c, r.values[c] ?? null]))),
    null,
    2,
  );
}

// Generated statement for the user to review, same trust boundary as the WHERE clause: every value is quoted text or
// bare NULL. Identifiers via `quoteIdent`, values via `quoteLiteral` (dialect-driven: `"col"` is a string on MySQL
// without ANSI_QUOTES and ClickHouse). A truncated value is never a literal (a comment names the column). Hex uses
// each dialect's binary literal (Postgres '\\x..', MySQL/SQLite X'..', ClickHouse unhex('..')); quoted "0x.." would
// store characters.
function binaryLiteral(dialect: SqlDialect | undefined, hex: string): string {
  if (dialect === 'postgres') return `'\\x${hex}'`;
  if (dialect === 'clickhouse') return `unhex('${hex}')`;
  return `X'${hex}'`;
}

export function rowsToInsert(
  qualifiedName: string,
  rows: RowSnapshot[],
  dialect: SqlDialect | undefined,
): string {
  if (rows.length === 0) return '';
  const columns = rows[0].columns;
  const columnList = columns.map((c) => quoteIdent(dialect, c)).join(', ');
  const truncatedColumns = new Set<string>();
  const valueLines = rows.map((r) => {
    const values = columns.map((c) => {
      if (r.truncated?.has(c)) {
        truncatedColumns.add(c);
        return 'NULL';
      }
      const v = r.values[c];
      if (v === null || v === undefined) return 'NULL';
      if (r.binary?.has(c) && /^0x[0-9a-fA-F]*$/.test(v)) return binaryLiteral(dialect, v.slice(2));
      return quoteLiteral(dialect, v);
    });
    return `  (${values.join(', ')})`;
  });
  const truncatedNote =
    truncatedColumns.size > 0
      ? `-- ${[...truncatedColumns].join(', ')} truncated in the grid — NULL substituted, not the real value\n`
      : '';
  return `${truncatedNote}INSERT INTO ${qualifiedName} (${columnList})\nVALUES\n${valueLines.join(',\n')};`;
}

/** TSV if `text` has a tab; a single value if it has neither tab nor newline or its CSV parse is ragged; else CSV.
 *  The single-value case keeps a copied `Main St, Apt 4` or multi-line value from splitting: a round trip reproduces
 *  the one value. */
export function parseDelimited(text: string): string[][] {
  const normalized = text.replace(/\r\n/g, '\n');
  if (normalized.includes('\t')) {
    return parseDelimitedText(normalized, '\t');
  }
  if (!normalized.includes('\n')) {
    return [[normalized]];
  }
  // Ragged CSV output means the text is prose or a snippet (JSON, code), not delimited data. A
  // rectangular grid, single-column included, is what a same-app column copy produces.
  const rows = parseCsv(normalized);
  const width = rows[0]?.length ?? 0;
  return rows.every((r) => r.length === width) ? rows : [[normalized]];
}

function parseCsv(text: string): string[][] {
  return parseDelimitedText(text, ',');
}

// Shared quoted-field-aware state machine for `parseCsv` and the TSV branch. A bare `split` lacks the
// trailing-empty-row guard (clipboard sources end with a newline, producing a bogus row) and quote-awareness for
// `tsvField` values.
function parseDelimitedText(text: string, delimiter: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let inQuotes = false;
  let i = 0;
  const n = text.length;

  while (i < n) {
    const c = text[i];
    if (inQuotes) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        inQuotes = false;
        i++;
        continue;
      }
      field += c;
      i++;
      continue;
    }
    // RFC 4180: a quote opens a quoted section only at field start; mid-field it is literal (`12"`).
    if (c === '"' && field === '') {
      inQuotes = true;
      i++;
      continue;
    }
    if (c === delimiter) {
      row.push(field);
      field = '';
      i++;
      continue;
    }
    if (c === '\n') {
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
      i++;
      continue;
    }
    field += c;
    i++;
  }
  row.push(field);
  rows.push(row);
  // A trailing newline in the source produces one bogus all-empty trailing row — drop it.
  if (rows.length > 1) {
    const last = rows[rows.length - 1];
    if (last.length === 1 && last[0] === '') rows.pop();
  }
  return rows;
}
