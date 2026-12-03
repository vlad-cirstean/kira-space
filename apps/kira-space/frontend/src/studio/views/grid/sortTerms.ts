// ORDER BY text yields a `text` sort clearing header indicators, yet "a asc, b desc" should show
// there. Display-only parse; never feeds `state.sort`.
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
