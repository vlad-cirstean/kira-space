import type { Handover } from '../wire';

const name = (d: Handover): string => d.targetLabel || d.targetBranchId || '';

// Twin of Go model.JoinDrafts: a lone draft unchanged, else the untargeted draft first, then one
// "## <label>" section per target in label order.
export function joinDrafts(drafts: readonly Handover[]): string {
  if (drafts.length === 0) return '';
  const only = drafts[0];
  if (drafts.length === 1 && only) return only.body;
  const sorted = [...drafts].sort((a, b) => {
    const ua = !a.targetBranchId;
    const ub = !b.targetBranchId;
    if (ua !== ub) return ua ? -1 : 1;
    const na = name(a);
    const nb = name(b);
    if (na !== nb) return na < nb ? -1 : 1;
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
  return sorted
    .map((d) => {
      const body = d.body.trim();
      return d.targetBranchId ? `## ${name(d)}\n\n${body}` : body;
    })
    .join('\n\n');
}
