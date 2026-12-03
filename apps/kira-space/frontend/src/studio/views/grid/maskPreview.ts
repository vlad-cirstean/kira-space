// The grid preview's masking transform and tag cache.
//
// The grid toggle is a preview, not a control: the security boundary is the MCP path
// (internal/dbmcp/render.go), where the user is not the adversary. This lets a human see what an
// AI client sees, over their own data on their own machine. Find/search (grid/search.ts) stays
// over raw values; copy-column-values follows display (SlickGridHost.vue's columnValuesFor) and
// masks when preview is on. A cache miss degrades to less information, never a leaked one.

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
 * tagged once ("precompute tags per page, not per render": SlickGrid's cellFormatter is
 * synchronous and Web Crypto's HMAC is not). Empty when there is no key (no correlating rule has
 * minted one, or the connection has none): every miss then redacts without a tag, fail-closed.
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
 * The synchronous `(CellView, field) => CellView` transform for `createDisplayValueExtractor`'s
 * fourth parameter; reads the precomputed tag cache, never awaits.
 *
 * **Always returns a NEW object; never mutates `view`.** `page.ts`'s `store.cachedView` memoises
 * the `CellView` `cell()` returns; writing `view.text = masked` would poison that cache for the
 * tab's lifetime, surviving a preview toggle-off until reload. The file's key invariant.
 *
 * A NULL cell, or a column with no matching rule, returns `view` itself: no allocation, `masked`
 * stays absent.
 *
 * Memoizes the masked text per `(field, raw text)` for this instance's lifetime: word split and
 * grapheme segmentation otherwise re-ran for every repeated value and every re-render/scroll of an
 * unchanged page. Build one instance per (rules, tagCache) pair (SlickGridHost.vue's
 * `maskTransform`), not per cell. `truncated` is read from `view` fresh each call (it says nothing
 * about the masked text).
 *
 * Two-level (`field -> rawText -> masked`), not one map keyed by `` `${field}\0${text}` ``, which
 * concatenated the whole raw cell text on every call, hits included. The per-field map is small
 * and the inner lookup reads `view.text` directly. No retention bound: the instance lives one page
 * load or preview toggle (SlickGridHost.vue rebuilds it in refreshMaskFolding/refreshMaskTagCache
 * on every pageVersion bump), not the tab's session.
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
