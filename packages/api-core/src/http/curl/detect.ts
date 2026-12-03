// A false positive replaces the user's whole request (method, URL, headers, body) with whatever
// parseCurl makes of a string that was never a curl command, when they only wanted to paste a URL.

/** Shells and docs routinely prefix a copied command with a prompt. Recognised and skipped, so
 *  pasting straight out of a terminal transcript or a README works. */
const PROMPT_PREFIXES = ['$ ', '# ', '> ', '❯ ', '% '];

/** A `\`-continued command arrives as several lines; the *first* non-empty one is what decides. */
function firstMeaningfulLine(text: string): string {
  for (const raw of text.split('\n')) {
    let line = raw.trim();
    if (line === '') continue;
    for (const prefix of PROMPT_PREFIXES) {
      if (line.startsWith(prefix)) {
        line = line.slice(prefix.length).trimStart();
        break;
      }
    }
    return line;
  }
  return '';
}

/**
 * True when `text` is a curl command this app should parse rather than paste literally. The rules,
 * and why:
 * - the first meaningful line's first token is exactly `curl` (or a path ending in `/curl`, as a command copied from a script arrives), never merely starting with it, so `curlOptions`, `curl-config` and a URL like `https://x.dev/curl` are left alone;
 * - the token is followed by whitespace and something else, so the bare word `curl` pasted alone
 *   does not blank the current request;
 * - `.exe` is accepted for a command copied from a Windows shell.
 */
export function looksLikeCurlCommand(text: string): boolean {
  const line = firstMeaningfulLine(text);
  const match = /^(?:"([^"]*)"|'([^']*)'|(\S+))(\s[\s\S]*)?$/.exec(line);
  if (!match) return false;
  const command = match[1] ?? match[2] ?? match[3] ?? '';
  const rest = match[4] ?? '';
  if (rest.trim() === '') return false;

  return isCurlCommandName(command);
}

/** True for `curl` or `curl.exe` under any `/` or `\` path, any case. */
export function isCurlCommandName(command: string): boolean {
  const base = (command.split(/[/\\]/).pop() ?? '').toLowerCase();
  return base === 'curl' || base === 'curl.exe';
}
