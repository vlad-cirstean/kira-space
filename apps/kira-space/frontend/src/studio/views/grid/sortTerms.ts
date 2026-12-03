// Typing in the ORDER BY box always produces a `text` sort that "clears the header indicators" (keeps pagination on
// `offset`), yet "a asc, b desc" should show in the headers. This best-effort, display-only parse recovers per-column
// direction and position; a term matching no real column is skipped. Never feeds `state.sort`.
export function parseTextSortTerms(
  text: string,
  knownColumns: readonly string[],
): { column: string; direction: 'asc' | 'desc' }[] {
  const known = new Set(knownColumns);
  const terms: { column: string; direction: 'asc' | 'desc' }[] = [];
  for (const raw of text.split(',')) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const match = trimmed.match(/^(?:"([^"]+)"|`([^`]+)`|(\w+)\b)\s*(desc|asc)?/i);
    const name = match?.[1] ?? match?.[2] ?? match?.[3];
    if (!name || !known.has(name)) continue;
    terms.push({ column: name, direction: match?.[4]?.toLowerCase() === 'desc' ? 'desc' : 'asc' });
  }
  return terms;
}
