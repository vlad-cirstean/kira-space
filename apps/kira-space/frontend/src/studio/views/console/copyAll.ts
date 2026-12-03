import { prettyJson } from '../../beautify';
import {
  beautifyShellText,
  toPlainJson,
  toRelaxedText,
  toShellText,
} from '../shared/document/ejson';

export type CopyAllFormat = 'plain' | 'shell' | 'canonical' | 'relaxed';

function indented(text: string): string {
  return text
    .split('\n')
    .map((line) => `  ${line}`)
    .join('\n');
}

// Copy-all shape: `[` + each row's pretty text comma-joined + `]`; plain textual assembly, so a row that does not
// scan still lands unindented.
export function jsonArrayOf(items: readonly string[]): string {
  return `[\n${items.map((item) => indented(item)).join(',\n')}\n]`;
}

// `toShellText` always pretty-prints; one document per line needs the opposite, so compose with `beautifyShellText`'s
// 'compact' mode.
function compactShellText(body: string): string {
  const indentedText = toShellText(body);
  const compacted = beautifyShellText(indentedText, 'compact');
  return compacted.ok ? compacted.text : indentedText;
}

/** Every displayed document in one copy format; runs inline for small pages, on the parse worker for large ones. */
export function copyAllDocuments(format: CopyAllFormat, bodies: readonly string[]): string {
  switch (format) {
    case 'plain':
      return jsonArrayOf(bodies.map(toPlainJson));
    case 'shell':
      return bodies.map(compactShellText).join('\n');
    case 'canonical':
      return jsonArrayOf(bodies.map(prettyJson));
    case 'relaxed':
      return jsonArrayOf(bodies.map(toRelaxedText));
  }
}
