import type { MonacoModule } from './monaco';

// Paint-only overlay: `colorize()` returns flat HTML with no offsets, so this module walks it once
// to re-derive them, then merges highlight boundaries.

/** Never overlapping, never gapped inside `[0, textLength)`. */
export interface ClassRun {
  from: number;
  to: number;
  classes: readonly string[];
}

interface BaseRun {
  from: number;
  to: number;
  classes: readonly string[];
}

interface HighlightRange {
  from: number;
  to: number;
  class: string;
}

/** Boundary merge of syntax runs and highlight ranges; a classless run is dropped. A zero-width
 * or out-of-range range is clamped or dropped, never thrown. */
export function mergeHighlightRanges(
  textLength: number,
  base: readonly BaseRun[],
  ranges: readonly HighlightRange[],
): ClassRun[] {
  const validRanges = ranges
    .map((r) => ({ ...r, from: Math.max(0, r.from), to: Math.min(textLength, r.to) }))
    .filter((r) => r.from < r.to);

  const cuts = new Set<number>([0, textLength]);
  for (const b of base) {
    cuts.add(Math.max(0, Math.min(textLength, b.from)));
    cuts.add(Math.max(0, Math.min(textLength, b.to)));
  }
  for (const r of validRanges) {
    cuts.add(r.from);
    cuts.add(r.to);
  }
  const points = [...cuts].sort((a, b) => a - b);

  const out: ClassRun[] = [];
  // `base` tiles and `points` is sorted, so a forward-only pointer finds each base run in amortized
  // O(1).
  let baseIdx = 0;
  for (let i = 0; i < points.length - 1; i++) {
    const from = points[i];
    const to = points[i + 1];
    if (from >= to) continue;
    while (baseIdx < base.length && base[baseIdx].to <= from) baseIdx++;
    const baseRun =
      baseIdx < base.length && base[baseIdx].from <= from && from < base[baseIdx].to
        ? base[baseIdx]
        : undefined;
    const classes = [...(baseRun?.classes ?? [])];
    for (const r of validRanges) {
      if (r.from <= from && from < r.to) classes.push(r.class);
    }
    if (classes.length === 0) continue;
    // Coalesce when the previous run ends here with the same classes: colorize() can split one
    // token across two spans.
    const prev = out[out.length - 1];
    if (prev && prev.to === from && sameClasses(prev.classes, classes)) {
      prev.to = to;
    } else {
      out.push({ from, to, classes });
    }
  }
  return out;
}

function sameClasses(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((c, i) => c === b[i]);
}

// Monaco rewrites every U+0020 into U+00A0 (verified in 0.56.0); decode it back, or `parsedText ===
// text` fails and range highlights are lost.
const TOKEN_SPAN_RE = /<span class="([^"]+)">([\s\S]*?)<\/span>/g;

function decodeEntities(s: string): string {
  return s
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/\u00a0/g, ' '); // NBSP -> space, see the comment above `TOKEN_SPAN_RE`.
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/** Exported for the unit test. */
export function parseColorizedLine(html: string): { text: string; runs: BaseRun[] } {
  let text = '';
  const runs: BaseRun[] = [];
  TOKEN_SPAN_RE.lastIndex = 0;
  for (let match = TOKEN_SPAN_RE.exec(html); match !== null; match = TOKEN_SPAN_RE.exec(html)) {
    const className = match[1];
    const decoded = decodeEntities(match[2]);
    const from = text.length;
    text += decoded;
    runs.push({ from, to: text.length, classes: [className] });
  }
  return { text, runs };
}

/** `colorize()` is async (lazy Monarch grammar loads), so the first paint is plain text. */
export async function paintOverlayHtml(
  mod: MonacoModule,
  text: string,
  languageId: string,
  ranges: readonly HighlightRange[],
): Promise<string> {
  if (text === '') return '';
  const colorized = await mod.editor.colorize(text, languageId, { tabSize: 2 });
  const { text: parsedText, runs } = parseColorizedLine(colorized);
  // `plaintext` has no tokenizer, so `runs` is empty: paint `ranges` on one classless run. A
  // mismatch with non-empty `runs` falls back to plain text.
  if (parsedText !== text && runs.length === 0) return paintRangesHtml(text, ranges);
  if (parsedText !== text) return escapeHtml(text);
  return runsToHtml(text, mergeHighlightRanges(text.length, runs, ranges));
}

function runsToHtml(text: string, merged: readonly ClassRun[]): string {
  let html = '';
  let cursor = 0;
  for (const run of merged) {
    if (run.from > cursor) html += escapeHtml(text.slice(cursor, run.from));
    html += `<span class="${run.classes.join(' ')}">${escapeHtml(text.slice(run.from, run.to))}</span>`;
    cursor = run.to;
  }
  if (cursor < text.length) html += escapeHtml(text.slice(cursor));
  return html;
}

export function paintRangesHtml(text: string, ranges: readonly HighlightRange[]): string {
  if (text === '') return '';
  return runsToHtml(
    text,
    mergeHighlightRanges(text.length, [{ from: 0, to: text.length, classes: [] }], ranges),
  );
}

/** WebKit has only `caretRangeFromPoint`. `null` when the point is outside the overlay, like
 * `MonacoHost.posAtCoords`. */
export function overlayOffsetAtPoint(overlayEl: HTMLElement, x: number, y: number): number | null {
  const doc = overlayEl.ownerDocument;
  let node: Node | null = null;
  let nodeOffset = 0;
  if (typeof doc.caretPositionFromPoint === 'function') {
    const pos = doc.caretPositionFromPoint(x, y);
    if (!pos) return null;
    node = pos.offsetNode;
    nodeOffset = pos.offset;
  } else if (typeof doc.caretRangeFromPoint === 'function') {
    const range = doc.caretRangeFromPoint(x, y);
    if (!range) return null;
    node = range.startContainer;
    nodeOffset = range.startOffset;
  } else {
    return null;
  }
  if (!node || !overlayEl.contains(node)) return null;
  const walker = doc.createTreeWalker(overlayEl, NodeFilter.SHOW_TEXT);
  let total = 0;
  for (let current = walker.nextNode(); current; current = walker.nextNode()) {
    if (current === node) return total + nodeOffset;
    total += current.textContent?.length ?? 0;
  }
  return null;
}
