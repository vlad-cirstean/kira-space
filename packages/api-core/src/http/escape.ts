import { splitTemplateSpans } from './substitute';

export function goQueryEscapeLiteral(s: string): string {
  return encodeURIComponent(s)
    .replace(/[!*'()]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`)
    .replace(/%20/g, '+');
}

// A reference span is left untouched; only the literal spans around it are escaped.
export function goQueryEscape(s: string): string {
  return splitTemplateSpans(s)
    .map((span) => (span.isReference ? span.text : goQueryEscapeLiteral(span.text)))
    .join('');
}
