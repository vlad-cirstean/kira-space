// A false positive would replace the user's whole request with parseCurl's reading of a pasted URL.

/**
 * Shells and docs prefix copied commands with a prompt; skipped so pasting from a terminal
 * transcript or README works.
 */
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
 * True when `text` is a curl command to parse rather than paste. The first meaningful line's first
 * token must be exactly `curl` or end in `/curl` (not `curlOptions` or a URL ending `/curl`),
 * followed by something else; `.exe` is accepted.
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
