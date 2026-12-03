// A row is captured in display column order with effective (possibly staged) values, so a copy
// matches the screen.
import { quoteIdent, quoteLiteral, type SqlDialect } from './sqlIdent';

export interface RowSnapshot {
  columns: string[];
  values: Record<string, string | null>;
  // Cells engine-truncated (64 KiB): runnable formats such as `rowsToInsert` refuse the prefix.
  truncated?: ReadonlySet<string>;
  // Binary columns: text is the `0x<hex>` display form, which no engine reads back from a quoted
  // literal.
  binary?: ReadonlySet<string>;
}

// A cell is untrusted: a leading `= + - @` TAB or CR runs as a spreadsheet formula (CWE-1236);
// prefix a quote first.
function neutralizeFormulaPrefix(value: string): string {
  return /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
}

// TSV quotes a field with an embedded tab, quote or newline, or paste shifts columns. No
// `neutralizeFormulaPrefix`: plain Copy is not a spreadsheet export.
export function tsvField(value: string): string {
  if (/["\t\n\r]/.test(value)) return `"${value.replace(/"/g, '""')}"`;
  return value;
}

export function rowsToTsv(rows: RowSnapshot[]): string {
  return rows.map((r) => r.columns.map((c) => tsvField(r.values[c] ?? '')).join('\t')).join('\n');
}

// A console result can repeat column names and `values` is name-keyed: repeats get `_2`, `_3` at
// the snapshot boundary.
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

// `cellAt` is the grid's `displayCell`; `rows` may be non-contiguous so a filtered grid passes
// visible rows.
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

// For user review, same trust boundary as WHERE: values via `quoteLiteral`, identifiers via
// `quoteIdent`, truncated values never literal.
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

/** TSV if `text` has a tab; one value if no tab or newline, or ragged CSV; else CSV. */
export function parseDelimited(text: string): string[][] {
  const normalized = text.replace(/\r\n/g, '\n');
  if (normalized.includes('\t')) {
    return parseDelimitedText(normalized, '\t');
  }
  if (!normalized.includes('\n')) {
    return [[normalized]];
  }
  // Ragged CSV means prose or a snippet; a rectangular grid is what a same-app column copy
  // produces.
  const rows = parseCsv(normalized);
  const width = rows[0]?.length ?? 0;
  return rows.every((r) => r.length === width) ? rows : [[normalized]];
}

function parseCsv(text: string): string[][] {
  return parseDelimitedText(text, ',');
}

// A bare `split` lacks the trailing-empty-row guard and quote-awareness `tsvField` needs.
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
    // RFC 4180: a quote opens a quoted section only at field start; mid-field it is literal.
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
  // A trailing newline produces one bogus empty row: drop it.
  if (rows.length > 1) {
    const last = rows[rows.length - 1];
    if (last.length === 1 && last[0] === '') rows.pop();
  }
  return rows;
}
