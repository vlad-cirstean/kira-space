// Grid preview masking and tag cache. A preview only: the security boundary is
// internal/dbmcp/render.go.

import type { MaskingRule } from '@shared/domain/mask';
import { applyVisible, tag } from '@shared/domain/mask';
import { cellText, isNull, type TabularPage } from '@shared/protocol/page';
import type { CellView } from './page';

/**
 * page.ts's CellView plus the bit `cellFormatter` needs to mute a masked cell's `#TAG`; absent on
 * untouched cells.
 */
export type MaskedCellView = CellView & { masked?: boolean };

/**
 * Page tag cache: each real value tagged once, since cellFormatter is synchronous and HMAC is not.
 * No key: misses redact untagged.
 */
export async function buildMaskTagCache(
  page: TabularPage,
  rules: ReadonlyMap<string, MaskingRule>,
  key: Uint8Array | null,
): Promise<Map<string, string>> {
  const cache = new Map<string, string>();
  if (!key || key.length === 0 || rules.size === 0) return cache;

  const decoder = new TextDecoder();
  const distinct = new Set<string>();
  for (let col = 0; col < page.columns.length; col++) {
    const rule = rules.get(page.columns[col].name.toLowerCase());
    if (!rule?.correlate || rule.kind === 'number') continue;
    const chunk = page.chunks[col];
    for (let row = 0; row < page.rowCount; row++) {
      if (isNull(chunk, row)) continue;
      const value = cellText(chunk, row, decoder);
      // apply()/Apply() never tag an empty string; matching that avoids minting a tag the transform
      // never uses.
      if (value === '') continue;
      distinct.add(value);
    }
  }
  if (distinct.size === 0) return cache;

  await Promise.all(
    Array.from(distinct, async (value) => {
      cache.set(value, await tag(key, value));
    }),
  );
  return cache;
}

/**
 * Transform over the tag cache. **Always returns a NEW object**: `store.cachedView` memoises it, so
 * a write would poison it.
 */
export function createMaskPreviewTransform(
  rules: ReadonlyMap<string, MaskingRule>,
  tagCache: ReadonlyMap<string, string>,
): (view: CellView, field: string) => MaskedCellView {
  const textCacheByField = new Map<string, Map<string, string>>();
  return (view, field) => {
    if (view.isNull) return view;
    // Mirrors apply()/Apply()'s `''` short-circuit: empty string is never tagged.
    if (view.text === '') return view;
    const lowerField = field.toLowerCase();
    const rule = rules.get(lowerField);
    if (!rule) return view;
    let fieldCache = textCacheByField.get(lowerField);
    if (!fieldCache) {
      fieldCache = new Map();
      textCacheByField.set(lowerField, fieldCache);
    }
    let text = fieldCache.get(view.text);
    if (text === undefined) {
      const visible = applyVisible(rule, view.text);
      const suffix =
        rule.correlate && rule.kind !== 'number' ? (tagCache.get(view.text) ?? '') : '';
      text = visible + suffix;
      fieldCache.set(view.text, text);
    }
    return { text, isNull: false, truncated: view.truncated, masked: true };
  };
}
