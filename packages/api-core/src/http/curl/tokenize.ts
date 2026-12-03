import { split } from 'shlex';
import type { TextRef } from '../../lib/textRef';
import { isCurlCommandName } from './detect';

// The shell-quoting half of curl parsing is `shlex@3.0.0` — this
// module is the whole of that half. `split()` is called with no options, so ANSI-C (`$'…'`) and
// locale (`$"…"`) quoting stay on and no environment substitution ever happens:
// `$TOKEN` and `{{token}}` both survive a paste untouched.
//
// The warning vocabulary is a closed union (mirrors internal/postman's own warning kinds) —
// defined here rather than in parse.ts because tokenize.ts is pinned to "shlex only" as its one
// dependency, and this module's own TokenizeResult already needs the type. index.ts
// re-exports CurlWarning/CurlWarningKind for the package's public API (the array itself has no
// consumer outside this file, only the derived type does).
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

// Nothing here is ever executed — this app never runs a shell — but a bare `;`, `|`, `&`,
// `&&`, `||`, `>`, `>>`, `<` or `#` is where a naive walk would start mistaking the rest of the
// line (an `rm -rf /` after a `;`) for more curl arguments. shlex has no notion of shell syntax
// above the word level, so these only ever appear as their own token when they were bare in
// the source — a quoted `;` comes back as part of its own argument, never as this exact string.
const SHELL_OPERATORS = new Set(['|', '||', '&', '&&', ';', '>', '>>', '<', '#']);

/**
 * Turns pasted curl text into `argv`.
 *
 * 1. `shlex.split` does the lexing (quotes, escapes, ANSI-C `$'…'`). An unterminated quote or trailing escape throws; the
 *    throw is caught here and returned as `{ok:false, error}`, a legible parse error rather than an uncaught exception.
 * 2. A leading token equal to `curl` or ending `/curl` is dropped silently (a full paste including the command name).
 *    Anything else stays where it was: the flag table (parse.ts) decides meaning, so a fragment starting at `-X POST`
 *    parses with no special-casing, and an unexpected leading word becomes a non-flag argument for the URL-pick /
 *    multiple-urls rule (no separate warning kind exists; the union is closed).
 * 3. The walk stops at the first bare shell operator, keeping every token before it and emitting a `shell-operator`
 *    warning naming what was dropped.
 * /
 */
export function tokenize(text: string): TokenizeResult {
  // shlex reads `\` before `\r` as an escaped `\r` token, so CRLF continuations would leak "\r" argv entries.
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
