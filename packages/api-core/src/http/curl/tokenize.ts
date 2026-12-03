import { split } from 'shlex';
import type { TextRef } from '../../lib/textRef';
import { isCurlCommandName } from './detect';

// The shell-quoting half of curl parsing is `shlex@3.0.0`; this module is all of that half.
const CURL_WARNING_KINDS = [
  'shell-operator',
  'unknown-flag',
  'unsupported-flag',
  'method-coerced',
  'multiple-urls',
  'header-malformed',
  'data-file-inline',
  'unresolved-file',
  'form-file-content',
  'form-filename',
  'implied-content-type',
  'credential-in-command',
  'no-url',
] as const;
export type CurlWarningKind = (typeof CURL_WARNING_KINDS)[number];
export interface CurlWarning {
  kind: CurlWarningKind;
  detail: TextRef;
}

export type TokenizeResult =
  | { ok: true; argv: string[]; warnings: CurlWarning[] }
  | { ok: false; error: string };

// Bare shell operators would make a naive walk read the rest of the line (`rm -rf /` after `;`) as
// curl arguments; nothing is executed.
const SHELL_OPERATORS = new Set(['|', '||', '&', '&&', ';', '>', '>>', '<', '#']);

/**
 * Turns pasted curl text into `argv`: `shlex.split` lexes (an unterminated quote returns
 * `{ok:false, error}`), a leading `curl` token is dropped, and the walk stops at the first bare
 * shell operator with a `shell-operator` warning.
 */
export function tokenize(text: string): TokenizeResult {
  // shlex reads `\` before `\r` as an escaped `\r` token, so CRLF continuations would leak "\r"
  // argv entries.
  text = text.replace(/\r\n?/g, '\n');
  // The command word is dropped before shlex: it consumes the backslashes of a Windows path.
  const command = /^\s*(?:"([^"]*)"|'([^']*)'|(\S+))/.exec(text);
  if (command && isCurlCommandName(command[1] ?? command[2] ?? command[3] ?? '')) {
    text = text.slice(command[0].length);
  }
  let argv: string[];
  try {
    argv = split(text);
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }

  const warnings: CurlWarning[] = [];
  const stopIndex = argv.findIndex((token) => SHELL_OPERATORS.has(token));
  if (stopIndex !== -1) {
    const dropped = argv.slice(stopIndex);
    warnings.push({
      kind: 'shell-operator',
      detail: { key: 'workbench.apiImport.shellOperator.body', params: { token: dropped[0] } },
    });
    argv = argv.slice(0, stopIndex);
  }

  return { ok: true, argv, warnings };
}
