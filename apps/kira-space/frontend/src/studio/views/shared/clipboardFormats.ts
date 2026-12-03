// Clipboard formatting for grid row copy and paste. A row is captured as its *display* column order
// plus effective (possibly-staged) values, never the raw page/decode cache, so a copy matches the screen.
import { quoteIdent, quoteLiteral, type SqlDialect } from './sqlIdent';

export interface RowSnapshot {
  columns: string[];
  values: Record<string, string | null>;
  // Which of `values` came from a cell the engine truncated (its 64 KiB display cap) — so a format
  // that generates something meant to be *run* (rowsToInsert) can refuse to treat the truncated
  // prefix as the real value, the same reason such a cell is non-editable in the grid itself.
  // Optional: most snapshot builders have no truncation to report.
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

// TSV has no native quoting, but spreadsheet clipboard TSV does: a field with an embedded tab, quote
// or newline is wrapped in double quotes with `"` doubled, as in `csvField`. Without it such a value
// shifted columns or split a row on paste back into this grid.
// Does not call neutralizeFormulaPrefix: plain Copy is not a spreadsheet-bound export (the mitigation
// belongs on `csvField` and `rowsToInsert`), and applying it here wrote `'-5` for a copied `-5`, which
// pasted back as the literal `'-5`. Exported so a single-cell copy (SlickGridHost.vue's `onCopy`,
// menu.ts's cell Copy) uses the same quoting as a one-cell range copy.
export function tsvField(value: string): string {
  if (/["\t\n\r]/.test(value)) return `"${value.replace(/"/g, '""')}"`;
  return value;
}

export function rowsToTsv(rows: RowSnapshot[]): string {
  return rows.map((r) => r.columns.map((c) => tsvField(r.values[c] ?? '')).join('\t')).join('\n');
}

// A console result routinely repeats a column name (`SELECT a.id, b.id FROM a
// JOIN b`, `SELECT 1 AS x, 2 AS x` — ConsoleSlickGrid.vue's own comment says so). RowSnapshot keys
// `values` by name, so a repeated name's later occurrence silently overwrote the earlier one's
// entry — row copy showed the same value under both headers, and JSON dropped a key entirely.
// Every occurrence past a name's first is suffixed `_2`, `_3`, … skipping ahead past any generated
// name that collides with a genuinely different column already using it — a positional fix at the
// snapshot-building boundary, so rowsToTsv/rowsToCsv/rowsToJson stay name-keyed and unchanged.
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

// A cell/range/column copy reads the same displayed values as a row copy. `cellAt` is the grid's
// `displayCell`, a parameter because these selections are addressed by (row, display column). `rows`
// is an explicit, possibly non-contiguous list (never a `[r0,r1]` bound) so a filtered grid passes
// only the visible rows within a range.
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

// A generated statement for the user to review/edit, same trust boundary as the WHERE clause: every
// value is quoted text (or bare NULL), never a typed literal. Columns go through `quoteIdent` and
// values through `quoteLiteral`, both dialect-driven (a `"col"` is a string literal on MySQL without
// ANSI_QUOTES and on ClickHouse). A value the engine truncated is never written as a literal: a
// comment names the column instead, since inserting its 64 KiB prefix would silently corrupt the copy.
// Hex bytes as each dialect's binary literal: Postgres reads '\\x..' as bytea, MySQL and SQLite
// X'..', ClickHouse unhex('..'). A quoted "0x.." would store the characters, not the bytes.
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

/** TSV if `text` contains a tab character; one single value if it has neither a tab nor a newline
 *  or its CSV parse is ragged; otherwise CSV (quoted-field aware).
 *
 *  The "one single value" case is new. Before it, any clipboard text with no
 *  tab fell through to parseCsv regardless of source — a single cell copied from this app itself
 *  (`Main St, Apt 4`, `[1,2]`) split on commas into two+ columns and, for a multi-line value,
 *  split into rows. A single-cell copy/paste round trip must reproduce the one value it copied,
 *  not reparse it as delimited data no tab or newline ever signaled. */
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

// The shared quoted-field-aware state machine behind `parseCsv` and the TSV branch of `parseDelimited`.
// A bare `split` has neither the trailing-empty-row guard (every clipboard source ends with a newline,
// producing a bogus row that blanks or inserts the row below the paste) nor quote-awareness for values
// `tsvField` wraps.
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
