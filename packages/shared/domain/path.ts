// A pure, generic path normalizer with no store/state dependency, used by the app's terminal-session
// bookkeeping (state/terminals.ts, state/terminalTabs.ts, state/coderepos.ts).
export function canonicalPath(p: string): string {
  const normalized = p.normalize('NFC');
  const stripped = normalized.replace(/[/\\]+$/, '');
  // F13: the filesystem root ('/', or a run of slashes that normalizes to it) has no non-separator
  // suffix to strip down to -- stripping it to '' produces a relative-looking empty string Go's
  // own terminal.ValidateOpen then rejects as not absolute. Keep one separator instead of none.
  if (stripped === '' && /^[/\\]/.test(normalized)) return normalized[0];
  return stripped;
}
