import type { ProofView } from '@shared/domain/proof';

const ICONS: Record<ProofView, string> = {
  table: 'table',
  document: 'json',
  keyvalue: 'symbol-key',
  markdown: 'markdown',
  image: 'file-media',
};

export function proofViewIcon(view: ProofView): string {
  return ICONS[view];
}
