import type { NodeKind } from '@shared/domain/tree';
import type { TypeClass } from '@shared/protocol/page';

const KIND_ICON: Record<NodeKind, string> = {
  connection: 'plug',
  database: 'database',
  schema: 'symbol-namespace',
  table: 'table',
  view: 'eye',
  matview: 'symbol-structure',
  sequence: 'list-ordered',
  function: 'symbol-method',
  column: 'symbol-string', // overridden by columnTypeIcon() when the data type is known
  collection: 'json',
  namespace: 'symbol-namespace',
  key: 'tag',
  topic: 'broadcast',
  partition: 'symbol-array',
  consumerGroup: 'organization',
  queue: 'inbox',
  bucket: 'archive',
  prefix: 'folder',
  object: 'file',
};

// 'group' isn't a real NodeKind (it's a renderer-only synthetic tree row, project/grouping.ts)
// but TreeRowVm.kind carries it alongside every real NodeKind, so callers that pass a row's kind
// straight through (project/menus.ts's per-row-kind menu builders) need this to stay total.
export function nodeIcon(kind: NodeKind | 'group'): string {
  return kind === 'group' ? 'folder' : KIND_ICON[kind];
}

export type ColumnTypeCategory =
  | 'numeric'
  | 'boolean'
  | 'datetime'
  | 'json'
  | 'array'
  | 'uuid'
  | 'binary'
  | 'string'
  | 'other';

// A fallback guesser only: each Go adapter's typeClassFor() (internal/adapters/*) is authoritative,
// and wherever a ColumnDescriptor carries that verdict (grid, header tooltip, cell editor, console
// result) typeClassFor below reads it. The one caller without one is ColumnsSection.vue's Structure
// tab (a DESCRIBE-shaped ColumnMeta), so this approximates all four engines' rules from the string.
function columnTypeCategory(dataType: string): ColumnTypeCategory {
  let type = dataType.toLowerCase().trim();
  // ClickHouse wraps a real type, sometimes nested (`Nullable(Int32)`,
  // `LowCardinality(Nullable(...))`); nullability says nothing about the value kind, so strip every
  // wrapper in a loop before classifying.
  let unwrapped = type.match(/^(?:nullable|lowcardinality)\((.+)\)$/);
  while (unwrapped) {
    type = unwrapped[1];
    unwrapped = type.match(/^(?:nullable|lowcardinality)\((.+)\)$/);
  }
  // As mysql-family/read.ts's typeClassFor(): tinyint(1) is how MySQL/MariaDB spells boolean (a
  // `BOOLEAN` column reports this in COLUMN_TYPE); other tinyint widths are small integers.
  if (/^tinyint\(1\)/.test(type)) return 'boolean';
  // Every temporal spelling (postgres `timestamptz`/`timetz`/`interval`, MySQL `datetime`/`year`,
  // ClickHouse `Date32`/`DateTime64`/`Time64`). Before the numeric pattern because `interval`
  // starts with its "int" prefix. No trailing `\b`: "datetime" has no inner boundary and
  // `Date32`/`DateTime64(3)` need the bare-prefix match.
  if (/^(datetime|timestamptz|timestamp|timetz|time|date|year|interval)/.test(type))
    return 'datetime';
  // `u?int` catches ClickHouse's UInt8..256 beside int/bigint/smallint; `tinyint`/`mediumint` are
  // MySQL/MariaDB's; `money` is postgres's numeric type.
  if (
    /^(u?int|numeric|float|double|real|decimal|serial|bigint|smallint|tinyint|mediumint|money)/.test(
      type,
    )
  )
    return 'numeric';
  if (/^bool/.test(type)) return 'boolean';
  if (/^jsonb?/.test(type)) return 'json';
  // Postgres/MariaDB spell an array type `int[]`; ClickHouse spells it `Array(Int32)`.
  if (type.includes('[]') || /^array\(/.test(type)) return 'array';
  if (/^uuid/.test(type)) return 'uuid';
  // A blob/bytea/bit-string is neither text nor a number; every engine's typeClassFor has this
  // 'binary' bucket apart from 'text'.
  if (/^(bytea|blob|tinyblob|mediumblob|longblob|binary|varbinary|bit)\b/.test(type))
    return 'binary';
  // Every unambiguously textual spelling, MySQL's sized text family included (`longtext`/
  // `mediumtext`/`tinytext` do not start with "text"). `enum`/`set` are included: postgres and MySQL
  // typeClassFor give them the catch-all 'text', and ClickHouse puts `Enum8`/`Enum16` in TEXT_TYPES
  // (same bare-prefix match, no trailing `\b`).
  if (
    /^(char|varchar|character|nchar|nvarchar|n?text|tinytext|mediumtext|longtext|ntext|clob|string|citext|fixedstring|enum|set)/.test(
      type,
    )
  )
    return 'string';
  // What is left: geometry/geography, xml, network/range types, ClickHouse AggregateFunction/
  // Interval/Nothing, unrecognised custom types. No colour is assumed; every engine with an 'other'
  // bucket puts an unrecognised type there, not in 'text'.
  return 'other';
}

// The authoritative path: each engine's `typeClassFor()` already answered server-side, so a
// ColumnDescriptor carrying it is not re-guessed from `dataType`. binary/json fold into the
// uncoloured 'other', as the string guesser resolves them. Exported because the Slick grid host
// builds its per-column `tc-<category>` class from this, not from `typeClassColor`'s colour string.
export function categoryForTypeClass(typeClass: TypeClass): ColumnTypeCategory {
  switch (typeClass) {
    case 'number':
      return 'numeric';
    case 'boolean':
      return 'boolean';
    case 'temporal':
      return 'datetime';
    case 'text':
      return 'string';
    case 'binary':
    case 'json':
    case 'other':
      return 'other';
  }
}

const CATEGORY_ICON: Record<ColumnTypeCategory, string> = {
  numeric: 'symbol-numeric',
  boolean: 'symbol-boolean',
  datetime: 'calendar',
  json: 'symbol-object',
  array: 'symbol-array',
  uuid: 'symbol-key',
  binary: 'file-binary',
  string: 'symbol-string',
  other: 'symbol-misc',
};

export function columnTypeIcon(dataType: string): string {
  return CATEGORY_ICON[columnTypeCategory(dataType)];
}

// A per-type glyph for a Browse row's icon slot, like columnTypeIcon: the six redis types
// (RedisInsight's vocabulary minus ReJSON, unsupported here). No colour: these are container/
// structure classes, which CATEGORY_COLOR paints plain.
const REDIS_TYPE_ICON: Record<string, string> = {
  string: 'symbol-string', // same glyph CATEGORY_ICON.string uses
  hash: 'symbol-object', // a field→value map; CATEGORY_ICON.json's glyph
  list: 'list-ordered', // ordered, index-addressed — the 'sequence' kind's own glyph (KIND_ICON.sequence)
  set: 'symbol-enum', // unordered members
  zset: 'sort-precedence', // members ordered by score
  stream: 'pulse', // an append-only event log — not 'broadcast' (already "a Kafka topic", KIND_ICON.topic)
};

/** Falls back to the generic key glyph (KIND_ICON.key): a row whose type has not arrived (windowed
 *  fetch) must look like a plain row, never a wrong type; likewise `none` (a key gone by TYPE). */
export function redisTypeIcon(type: string | null | undefined): string {
  return (type && REDIS_TYPE_ICON[type]) || KIND_ICON.key;
}

/** The text a Browse row's own type badge shows — `undefined` for the same two cases
 *  redisTypeIcon falls back on (not arrived yet, or `none`), so a badge only ever names one of
 *  the six real vocabulary entries, never the string "none". The same lowercase spelling
 *  KeyValuePane.vue's own `keyvalue-type` badge renders (the "one term per concept" rule). */
export function redisTypeLabel(type: string | null | undefined): string | undefined {
  return type && REDIS_TYPE_ICON[type] ? type : undefined;
}

// Numeric/boolean/datetime reuse the VS Code Dark Modern syntax colours (`--kira-syntax-*`), not
// the connection-colour palette. number/boolean take the token VS Code gives that literal kind; no
// grammar has a "date" token, so datetime takes the one hue nothing else here claims (control-
// keyword magenta). json/array/binary/other stay plain foreground: a badge earns a colour only as
// an everyday scalar class. String and uuid render plain (strings must not stand out; uuid shares
// the token so the two never diverge).
const CATEGORY_COLOR: Record<ColumnTypeCategory, string> = {
  numeric: 'var(--kira-syntax-number)',
  boolean: 'var(--kira-syntax-keyword)',
  datetime: 'var(--kira-syntax-control)',
  json: 'var(--kira-fg)',
  array: 'var(--kira-fg)',
  uuid: 'var(--kira-fg)',
  binary: 'var(--kira-fg)',
  string: 'var(--kira-fg)',
  other: 'var(--kira-fg)',
};

// Literal classes mirror CATEGORY_COLOR for callers that paint text; no --color-syntax-control token exists.
const CATEGORY_TEXT_CLASS: Record<ColumnTypeCategory, string> = {
  numeric: 'text-syntax-number',
  boolean: 'text-syntax-keyword',
  datetime: 'text-(color:--kira-syntax-control)',
  json: 'text-fg',
  array: 'text-fg',
  uuid: 'text-fg',
  binary: 'text-fg',
  string: 'text-fg',
  other: 'text-fg',
};

export function columnTypeTextClass(dataType: string): string {
  return CATEGORY_TEXT_CLASS[columnTypeCategory(dataType)];
}

/** The authoritative counterpart of columnTypeTextClass, for a caller that already has a
 *  ColumnDescriptor's own typeClass in hand rather than just its dataType string — the grid, its
 *  header tooltip, the cell editor and a console result all do, and use this instead. */
export function typeClassColor(typeClass: TypeClass): string {
  return CATEGORY_COLOR[categoryForTypeClass(typeClass)];
}

export function typeClassTextClass(typeClass: TypeClass): string {
  return CATEGORY_TEXT_CLASS[categoryForTypeClass(typeClass)];
}
