import { formatRelative } from '@theme/format';
import type { CellFormat } from './formats';

// Timestamp parsing, formatting and shifting. detect.ts keeps ISO8601_RE and describeValue.

function pad(n: number, len = 2): string {
  return String(n).padStart(len, '0');
}

const MONTH_ABBR = [
  'JAN',
  'FEB',
  'MAR',
  'APR',
  'MAY',
  'JUN',
  'JUL',
  'AUG',
  'SEP',
  'OCT',
  'NOV',
  'DEC',
];

/** The spelling a value already used, so re-encoding is byte-shape-preserving. */
export interface TimestampShape {
  kind: 'epochSeconds' | 'epochMillis' | 'iso8601';
  /** iso8601 only: ' ' or 'T'; Postgres emits a space, JSON 'T'. */
  separator: ' ' | 'T';
  /** iso8601 only: how the original spelled its offset; 'none' is a bare clock time. */
  offset: 'none' | 'Z' | '+HH' | '+HH:MM' | '+HHMM';
  /** iso8601 only: the offset's minutes from UTC, so re-encoding keeps the zone. */
  offsetMinutes: number;
  /** iso8601/epochSeconds: sub-second digits of the original (0-9); 0 for epochMillis. */
  fractionDigits: number;
  /**
   * iso8601/epochSeconds: the original fraction's exact digits (may exceed `Date`'s ms); '' when
   * `fractionDigits` is 0.
   */
  fractionRaw: string;
  /** iso8601 only: true when the original had no time part (a `date` column). */
  dateOnly: boolean;
}

/** A plain shape for a format with no existing spelling to preserve. */
export function defaultShapeFor(kind: TimestampShape['kind']): TimestampShape {
  return {
    kind,
    separator: 'T',
    offset: kind === 'iso8601' ? 'Z' : 'none',
    offsetMinutes: 0,
    fractionDigits: 0,
    fractionRaw: '',
    dateOnly: false,
  };
}

function parseOffsetPart(raw: string | undefined): {
  style: TimestampShape['offset'];
  minutes: number;
} {
  if (!raw) return { style: 'none', minutes: 0 };
  if (raw === 'Z') return { style: 'Z', minutes: 0 };
  const m = /^([+-])(\d{2})(:?)(\d{2})?$/.exec(raw);
  if (!m) return { style: 'none', minutes: 0 }; // unreachable given ISO_PARTS_RE, kept total
  const sign = m[1] === '-' ? -1 : 1;
  const hh = Number(m[2]);
  const mm = m[4] ? Number(m[4]) : 0;
  const style: TimestampShape['offset'] = !m[4] ? '+HH' : m[3] ? '+HH:MM' : '+HHMM';
  return { style, minutes: sign * (hh * 60 + mm) };
}

// Same grammar as detect.ts's ISO8601_RE (the space separator is required: Postgres renders
// `timestamptz` that way) but with capture groups.
const ISO_PARTS_RE =
  /^(\d{4})-(\d{2})-(\d{2})(?:([T ])(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?(Z|[+-]\d{2}(?::?\d{2})?)?)?$/;

function parseIso8601Shaped(text: string): { date: Date; shape: TimestampShape } | null {
  const m = ISO_PARTS_RE.exec(text.trim());
  if (!m) return null;
  const [, y, mo, day, sep, h, mi, s, frac, offsetRaw] = m;
  const monthN = Number(mo);
  const dayN = Number(day);
  if (monthN < 1 || monthN > 12 || dayN < 1 || dayN > 31) return null;
  const dateOnly = sep === undefined;
  if (!dateOnly) {
    const hN = Number(h);
    const miN = Number(mi);
    const sN = s ? Number(s) : 0;
    if (hN > 23 || miN > 59 || sN > 60) return null; // 60: tolerate a leap-second text
  }
  const { style: offset, minutes: offsetMinutes } = parseOffsetPart(offsetRaw);
  const fractionDigits = frac ? frac.length : 0;
  const ms = frac ? Math.round(Number(`0.${frac}`) * 1000) : 0;
  // Date.UTC remaps years 0..99 to 1900+ (a `0001-01-01` sentinel became 1901). 2000 is a leap-year
  // placeholder; `setUTCFullYear` sets the year literally.
  const utcMs =
    Date.UTC(
      2000,
      monthN - 1,
      dayN,
      dateOnly ? 0 : Number(h),
      dateOnly ? 0 : Number(mi),
      dateOnly ? 0 : s ? Number(s) : 0,
      ms,
    ) -
    offsetMinutes * 60_000;
  const date = new Date(utcMs);
  date.setUTCFullYear(Number(y));
  if (Number.isNaN(date.getTime())) return null;
  return {
    date,
    shape: {
      kind: 'iso8601',
      separator: dateOnly ? 'T' : (sep as ' ' | 'T'),
      offset,
      offsetMinutes,
      fractionDigits,
      fractionRaw: frac ?? '',
      dateOnly,
    },
  };
}

/** The Date a timestamp-shaped cell represents, with the shape it was spelled in. */
export function parseTimestamp(
  format: CellFormat,
  text: string,
): { date: Date; shape: TimestampShape } | null {
  const t = text.trim();
  if (format === 'epochSeconds' || format === 'epochMillis') {
    // Bare `Number(t)` accepted `0x10`, `1e9` and `''` (0): a blank cell read as 1970-01-01. Only a
    // plain signed decimal is an epoch.
    const m = /^-?\d+(?:\.(\d+))?$/.exec(t);
    if (!m) return null;
    const n = Number(t);
    if (!Number.isFinite(n)) return null;
    const date = new Date(format === 'epochSeconds' ? n * 1000 : n);
    if (Number.isNaN(date.getTime())) return null;
    // The fraction round-trips only for epochSeconds; epochMillis keeps `fractionDigits` 0.
    const fractionRaw = format === 'epochSeconds' ? (m[1] ?? '') : '';
    return {
      date,
      shape: { ...defaultShapeFor(format), fractionDigits: fractionRaw.length, fractionRaw },
    };
  }
  if (format === 'iso8601') return parseIso8601Shaped(t);
  return null;
}

/**
 * Exact inverse of parseTimestamp: re-encodes to the original separator, offset spelling and
 * precision.
 */
export function encodeTimestamp(shape: TimestampShape, date: Date): string {
  if (shape.kind === 'epochSeconds') {
    // A fractional epoch-seconds value (`1700000000.5`) must round-trip: reuse the original digits
    // unless the ms value changed.
    if (shape.fractionDigits === 0) return String(Math.round(date.getTime() / 1000));
    // Split on sign and absolute value, not floor/modulo: -500ms is "-0.500", never "-1.500".
    const totalMs = date.getTime();
    const sign = totalMs < 0 ? '-' : '';
    const absMs = Math.abs(totalMs);
    const wholeSeconds = Math.floor(absMs / 1000);
    const msNow = String(absMs % 1000).padStart(3, '0');
    const msOriginal = shape.fractionRaw
      ? String(Math.round(Number(`0.${shape.fractionRaw}`) * 1000)).padStart(3, '0')
      : '000';
    const fraction =
      msNow === msOriginal
        ? shape.fractionRaw
        : msNow.padEnd(shape.fractionDigits, '0').slice(0, shape.fractionDigits);
    return `${sign}${wholeSeconds}.${fraction}`;
  }
  if (shape.kind === 'epochMillis') return String(date.getTime());

  // iso8601: shift by the shape's offset, then read UTC getters: right digits for any zone without
  // touching the runtime timezone.
  const shifted = new Date(date.getTime() + shape.offsetMinutes * 60_000);
  // Padded to 4 digits: ISO-8601 and `ISO_PARTS_RE` require it, or "901-01-01" would round-trip as
  // invalid.
  const y = pad(shifted.getUTCFullYear(), 4);
  const mo = pad(shifted.getUTCMonth() + 1);
  const d = pad(shifted.getUTCDate());
  if (shape.dateOnly) return `${y}-${mo}-${d}`;

  const h = pad(shifted.getUTCHours());
  const mi = pad(shifted.getUTCMinutes());
  const s = pad(shifted.getUTCSeconds());
  let text = `${y}-${mo}-${d}${shape.separator}${h}:${mi}:${s}`;
  if (shape.fractionDigits > 0) {
    // `Date` holds ms only, so a finer original (Postgres) cannot be regenerated: reuse its digits
    // while ms is unchanged, round only when it changed.
    const msNow = String(shifted.getUTCMilliseconds()).padStart(3, '0');
    // Round as `parseIso8601Shaped` built the ms field: truncating (".901743" gives "901", not 902)
    // would see a spurious change and drop precision.
    const msOriginal = shape.fractionRaw
      ? String(Math.round(Number(`0.${shape.fractionRaw}`) * 1000)).padStart(3, '0')
      : '000';
    const fraction =
      msNow === msOriginal
        ? shape.fractionRaw
        : msNow.padEnd(shape.fractionDigits, '0').slice(0, shape.fractionDigits);
    text += `.${fraction}`;
  }
  if (shape.offset === 'Z') {
    text += 'Z';
  } else if (shape.offset !== 'none') {
    const sign = shape.offsetMinutes < 0 ? '-' : '+';
    const abs = Math.abs(shape.offsetMinutes);
    const oh = pad(Math.floor(abs / 60));
    const om = pad(abs % 60);
    text +=
      shape.offset === '+HH'
        ? `${sign}${oh}`
        : shape.offset === '+HHMM'
          ? `${sign}${oh}${om}`
          : `${sign}${oh}:${om}`;
  }
  return text;
}

/** A decoded timestamp reading: local, then UTC, then a relative phrase. */
export interface TimestampReading {
  local: string;
  utc: string;
  relative: string;
}

// No query: the local half uses the runtime timezone; only the zone abbreviation comes from Intl,
// digits from the Date's getters.
function formatUtcAndLocal(d: Date): { local: string; utc: string } {
  const utc = `${MONTH_ABBR[d.getUTCMonth()]} ${pad(d.getUTCDate())} ${d.getUTCFullYear()}, ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())} UTC`;
  const zoneName =
    new Intl.DateTimeFormat(undefined, { timeZoneName: 'short' })
      .formatToParts(d)
      .find((p) => p.type === 'timeZoneName')?.value ?? '';
  const local = `${MONTH_ABBR[d.getMonth()]} ${pad(d.getDate())} ${d.getFullYear()}, ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())} ${zoneName}`;
  return { local, utc };
}

/** The translate-pane reading; CellEditorView calls it separately from describeValue. */
export function describeTimestamp(format: CellFormat, text: string): TimestampReading | null {
  const parsed = parseTimestamp(format, text);
  if (!parsed) return null;
  const { local, utc } = formatUtcAndLocal(parsed.date);
  return { local, utc, relative: formatRelative(parsed.date) };
}

/** 'YYYY-MM-DD HH:mm:ss[.fff]' in the chosen zone: the translate pane's field text. */
export function toEditableText(date: Date, zone: 'local' | 'utc', fractionDigits: number): string {
  const y = zone === 'utc' ? date.getUTCFullYear() : date.getFullYear();
  const mo = pad((zone === 'utc' ? date.getUTCMonth() : date.getMonth()) + 1);
  const d = pad(zone === 'utc' ? date.getUTCDate() : date.getDate());
  const h = pad(zone === 'utc' ? date.getUTCHours() : date.getHours());
  const mi = pad(zone === 'utc' ? date.getUTCMinutes() : date.getMinutes());
  const s = pad(zone === 'utc' ? date.getUTCSeconds() : date.getSeconds());
  let text = `${y}-${mo}-${d} ${h}:${mi}:${s}`;
  if (fractionDigits > 0) {
    const ms = String(zone === 'utc' ? date.getUTCMilliseconds() : date.getMilliseconds()).padStart(
      3,
      '0',
    );
    text += `.${ms.padEnd(fractionDigits, '0').slice(0, fractionDigits)}`;
  }
  return text;
}

const EDITABLE_RE = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?$/;

/** Inverse of toEditableText; `null` unless a complete, in-range datetime. */
export function fromEditableText(text: string, zone: 'local' | 'utc'): Date | null {
  const m = EDITABLE_RE.exec(text.trim());
  if (!m) return null;
  const [, y, mo, day, h, mi, s, frac] = m;
  const monthN = Number(mo);
  const dayN = Number(day);
  const hN = Number(h);
  const miN = Number(mi);
  const sN = s ? Number(s) : 0;
  if (monthN < 1 || monthN > 12 || dayN < 1 || dayN > 31 || hN > 23 || miN > 59 || sN > 60) {
    return null;
  }
  const ms = frac ? Math.round(Number(`0.${frac}`) * 1000) : 0;
  // Same two-digit-year remap as `parseIso8601Shaped`: build with a leap-year placeholder, then
  // `setFullYear`/`setUTCFullYear`, which never remap.
  const d =
    zone === 'utc'
      ? new Date(Date.UTC(2000, monthN - 1, dayN, hN, miN, sN, ms))
      : new Date(2000, monthN - 1, dayN, hN, miN, sN, ms);
  if (zone === 'utc') d.setUTCFullYear(Number(y));
  else d.setFullYear(Number(y));
  return Number.isNaN(d.getTime()) ? null : d;
}
