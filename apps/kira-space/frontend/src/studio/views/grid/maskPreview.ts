// The grid preview's masking transform and tag cache.
//
// The toggle is a preview, not a control: the security boundary is the MCP path
// (internal/dbmcp/render.go), so a human sees what an AI client sees over their own data. Find/search
// (grid/search.ts) stays over raw values; copy-column-values follows display and masks when preview
// is on. A cache miss degrades to less information, never a leaked one.

import type { MaskingRule } from '@shared/domain/mask';
import { applyVisible, tag } from '@shared/domain/mask';
import { cellText, isNull, type TabularPage } from '@shared/protocol/page';
import type { CellView } from './page';

/** page.ts's own CellView, plus the one bit cellFormatter needs to draw a masked cell's `#TAG`
 *  suffix muted (`.cell-masked`, SlickGridHost.vue's own cellFormatter) — absent (not `false`) on
 *  every untouched cell, so the common (preview off, or no rule on this column) case allocates
 *  nothing new and stays byte-for-byte what `cell()` already returned. */
export type MaskedCellView = CellView & { masked?: boolean };

/**
 * Builds one page's tag cache: every distinct real value across every correlating masked column,
 * tagged once (SlickGrid's cellFormatter is synchronous, Web Crypto's HMAC is not). Empty when
 * there is no key: every miss then redacts without a tag, fail-closed.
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

/**
 * The synchronous `(CellView, field) => CellView` transform for `createDisplayValueExtractor`;
 * reads the precomputed tag cache, never awaits.
 *
 * **Always returns a NEW object; never mutates `view`.** `page.ts`'s `store.cachedView` memoises
 * the `CellView`, so writing `view.text = masked` would poison it past a preview toggle-off.
 * A NULL cell or a column with no matching rule returns `view` itself.
 *
 * Memoizes masked text per `(field, raw text)` for this instance's lifetime (word split and
 * grapheme segmentation are costly per re-render). Build one instance per (rules, tagCache) pair
 * (SlickGridHost.vue's `maskTransform`). Two-level (`field -> rawText -> masked`), not a
 * `${field}\0${text}` key, which concatenated the whole cell text on every call. No retention
 * bound: SlickGridHost.vue rebuilds the instance on every pageVersion bump.
 */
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
