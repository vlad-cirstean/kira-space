// A pure, generic path normalizer with no store/state dependency, used by the app's terminal-session
// bookkeeping (state/terminals.ts, state/terminalTabs.ts, state/coderepos.ts).
export function canonicalPath(p: string): string {
  const normalized = p.normalize('NFC');
  const stripped = normalized.replace(/[/\\]+$/, '');
  // Keep one separator instead of none.
  if (stripped === '' && /^[/\\]/.test(normalized)) return normalized[0];
  return stripped;
}
