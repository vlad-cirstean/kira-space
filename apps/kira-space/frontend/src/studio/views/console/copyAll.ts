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

// Copy-all shape: `[`, each row pretty text comma-joined, `]`; plain textual assembly, so an
// unscannable row lands unindented.
export function jsonArrayOf(items: readonly string[]): string {
  return `[\n${items.map((item) => indented(item)).join(',\n')}\n]`;
}

// `toShellText` always pretty-prints; one document per line composes `beautifyShellText` compact
// mode.
function compactShellText(body: string): string {
  const indentedText = toShellText(body);
  const compacted = beautifyShellText(indentedText, 'compact');
  return compacted.ok ? compacted.text : indentedText;
}

/** Every displayed document in one copy format; inline for small pages, parse worker for large. */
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
