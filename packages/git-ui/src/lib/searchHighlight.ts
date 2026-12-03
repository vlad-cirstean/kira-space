/** Builds a fresh `g`-flagged copy of `pattern`: `matcher.ts` relies on the shared
 * non-global `RegExp` having no `lastIndex`. */
export interface HighlightRun {
  readonly text: string;
  readonly matched: boolean;
}

export function splitHighlights(text: string, pattern: RegExp): readonly HighlightRun[] {
  const flags = pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`;
  const global = new RegExp(pattern.source, flags);
  const runs: HighlightRun[] = [];
  let lastIndex = 0;
  for (const match of text.matchAll(global)) {
    const start = match.index;
    const matchedText = match[0];
    // A zero-length match (all-optional pattern) contributes no run; guard so the loop always advances.
    if (matchedText.length === 0) continue;
    if (start > lastIndex) runs.push({ text: text.slice(lastIndex, start), matched: false });
    runs.push({ text: matchedText, matched: true });
    lastIndex = start + matchedText.length;
  }
  if (lastIndex < text.length) runs.push({ text: text.slice(lastIndex), matched: false });
  return runs;
}
