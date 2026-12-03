import type { EditorLanguageId } from '@shared/domain/editor';
import { type MessageKey, t } from '@theme/i18n';
import {
  type BeautifyMode,
  type BeautifyResult,
  beautifyJson,
  beautifyXml,
} from '../../../beautify';

/** The closed vocabulary, common-first in three picker groups: read-directly formats, time, binary encodings. */
export const CELL_FORMATS = [
  'text',
  'json',
  'xml',
  'csv',
  'sql',
  'iso8601',
  'epochSeconds',
  'epochMillis',
  'base64',
  'hex',
] as const;
export type CellFormat = (typeof CELL_FORMATS)[number];

const FORMAT_LABEL_KEY: Record<CellFormat, MessageKey> = {
  text: 'common.plainText.label',
  json: 'common.copyFormat.json.label',
  xml: 'studio.cellEditor.format.xml.label',
  csv: 'studio.copy.format.csv.label',
  sql: 'studio.cellEditor.format.sql.label',
  iso8601: 'studio.cellEditor.format.iso8601.label',
  epochSeconds: 'studio.cellEditor.format.epochSeconds.label',
  epochMillis: 'studio.cellEditor.format.epochMillis.label',
  base64: 'studio.cellEditor.format.base64.label',
  hex: 'studio.cellEditor.format.hex.label',
};

/** The key stays `iso8601` (a stored override value and a Playwright attribute); only the label is wording. */
export function formatLabel(format: CellFormat): string {
  return t(FORMAT_LABEL_KEY[format]);
}

export function formatAutoLabel(format: CellFormat): string {
  return t('studio.cellEditor.format.auto.label', { format: formatLabel(format) });
}

/** One sentence per format, read by the picker rows (hover) and its trigger tooltip. Distinct from typeGlossary.ts (column types). */
export function formatHelp(format: CellFormat): string {
  return t(`studio.cellEditor.format.${format}.description`);
}

/** Where one group ends and the next begins in the picker. */
export const FORMAT_GROUPS: readonly (readonly CellFormat[])[] = [
  ['text', 'json', 'xml', 'csv', 'sql'],
  ['iso8601', 'epochSeconds', 'epochMillis'],
  ['base64', 'hex'],
];

/** Which Monaco grammar renders a format; `plain` means no language extension. */
export const FORMAT_LANGUAGE: Record<CellFormat, EditorLanguageId> = {
  text: 'plain',
  json: 'json',
  xml: 'xml',
  csv: 'plain',
  sql: 'sql',
  iso8601: 'plain',
  epochSeconds: 'plain',
  epochMillis: 'plain',
  base64: 'plain',
  hex: 'plain',
};

/** True only where a lossless reformatter exists: json and xml. */
export function canBeautify(format: CellFormat): boolean {
  return format === 'json' || format === 'xml';
}

/** Applies to the caller's current edit buffer, so beautifying after a hand-edit formats the edit. `json` and `xml` only (see `canBeautify`). */
export function beautifyFor(format: CellFormat, text: string, mode: BeautifyMode): BeautifyResult {
  if (format === 'json') return beautifyJson(text, mode);
  if (format === 'xml') return beautifyXml(text, mode);
  return {
    text,
    ok: false,
    reason: { key: 'studio.beautify.noFormatter.error', params: { format } },
  };
}
