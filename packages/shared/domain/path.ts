// Pure, generic path normalizer with no store/state dependency.
export function canonicalPath(p: string): string {
  const normalized = p.normalize('NFC');
  const stripped = normalized.replace(/[/\\]+$/, '');
  // Keep one separator instead of none.
  if (stripped === '' && /^[/\\]/.test(normalized)) return normalized[0];
  return stripped;
}
