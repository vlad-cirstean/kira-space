import type { PageSize } from '@shared/domain/tabs';

// The 10/100/1000/10000 page-size list, once. `maxPageSize` (Caps' optional ceiling) filters it to what the engine
// can serve; null/undefined keeps the full list.
export function pageSizeOptions(
  testidPrefix: '' | 'document-' | 'keyvalue-' | 'stream-',
  maxPageSize?: number | null,
): { value: PageSize; label: string; testid: string }[] {
  const all = [
    { value: 10, label: '10', testid: `${testidPrefix}page-size-10` },
    { value: 100, label: '100', testid: `${testidPrefix}page-size-100` },
    { value: 1000, label: '1k', testid: `${testidPrefix}page-size-1000` },
    { value: 10000, label: '10k', testid: `${testidPrefix}page-size-10000` },
  ] as const;
  if (maxPageSize == null) return all.slice();
  return all.filter((o) => o.value <= maxPageSize);
}
