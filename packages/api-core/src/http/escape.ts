import { goQueryEscapeLiteral } from './escapeLiteral';
import { splitTemplateSpans } from './substitute';

// A reference span is left untouched; only the literal spans around it are escaped.
export function goQueryEscape(s: string): string {
  return splitTemplateSpans(s)
    .map((span) => (span.isReference ? span.text : goQueryEscapeLiteral(span.text)))
    .join('');
}
