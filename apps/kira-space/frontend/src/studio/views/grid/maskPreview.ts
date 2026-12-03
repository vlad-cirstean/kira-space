// Grid preview masking transform and tag cache. The toggle is a preview, not a control: the security boundary is the
// MCP path (internal/dbmcp/render.go). Search stays over raw values; copy-column-values follows display. A cache miss
// degrades to less information, never a leak.

import type { MaskingRule } from '@shared/domain/mask';
import { applyVisible, tag } from '@shared/domain/mask';
import { cellText, isNull, type TabularPage } from '@shared/protocol/page';
import type { CellView } from './page';

/** page.ts's CellView plus the bit `cellFormatter` needs to mute a masked cell's `#TAG` (`.cell-masked`); absent (not
 *  `false`) on untouched cells so the common case allocates nothing. */
export type MaskedCellView = CellView & { masked?: boolean };

/** Builds one page's tag cache: every distinct real value across correlating masked columns, tagged once
 *  (cellFormatter is synchronous, Web Crypto HMAC is not). Empty without a key: every miss redacts without a tag
 *  (fail-closed). */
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
      // apply()/Apply() never tag an empty string (short-circuit to '' before tagging) — matching
      // that here keeps this cache from minting a tag createMaskPreviewTransform must never use.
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

/** Synchronous `(CellView, field) => CellView` transform for `createDisplayValueExtractor`; reads the precomputed tag
 *  cache. **Always returns a NEW object, never mutates `view`**: `store.cachedView` memoises it, so a write would
 *  poison it past a toggle-off. NULL cells and unruled columns return `view`. Memoizes masked text per `(field, raw
 *  text)` (word split and grapheme segmentation are costly), two-level to avoid concatenating cell text per call; no
 *  retention bound since SlickGridHost.vue rebuilds the instance per `pageVersion` bump. */
export function createMaskPreviewTransform(
  rules: ReadonlyMap<string, MaskingRule>,
  tagCache: ReadonlyMap<string, string>,
): (view: CellView, field: string) => MaskedCellView {
  const textCacheByField = new Map<string, Map<string, string>>();
  return (view, field) => {
    if (view.isNull) return view;
    // Mirror apply()/Apply()'s own value === '' short-circuit: an empty string carries nothing to
    // hide and is never tagged there, so the preview must not mask or tag it here either.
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
