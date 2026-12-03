// document.fonts.check() is true for any family, so test by canvas: the primary (first) family
// measures the same as a never-existing name only if it did not resolve.

const PROBE_TEXT = 'mmmmmmmmmmlliWWW0123456789 The quick brown fox';
const PROBE_SIZE = '72px'; // large enough that a genuinely different face measures differently
const BOGUS_PROBE_FAMILY = '"Kira Nonexistent Probe Font 9x7q"';

let measureCtx: CanvasRenderingContext2D | null = null;

function getMeasureCtx(): CanvasRenderingContext2D | null {
  if (measureCtx) return measureCtx;
  const canvas = document.createElement('canvas');
  measureCtx = canvas.getContext('2d');
  return measureCtx;
}

function measuredWidth(ctx: CanvasRenderingContext2D, font: string): number {
  ctx.font = font;
  return ctx.measureText(PROBE_TEXT).width;
}

// First entry of a family list, quotes kept: ctx.font parses the same verbatim string.
function primaryFamily(stack: string): string {
  return stack.split(',')[0]?.trim() || stack.trim();
}

/** Which CSS generic a stack's trailing fallback resolved to, for the "falls back to"
 * message; cosmetic, never the availability test. */
export function resolveFontFallback(stack: string): 'serif' | 'monospace' | 'sans-serif' | null {
  const ctx = getMeasureCtx();
  if (!ctx) return null;
  const target = measuredWidth(ctx, `${PROBE_SIZE} ${stack}`);
  if (target === measuredWidth(ctx, `${PROBE_SIZE} serif`)) return 'serif';
  if (target === measuredWidth(ctx, `${PROBE_SIZE} monospace`)) return 'monospace';
  if (target === measuredWidth(ctx, `${PROBE_SIZE} sans-serif`)) return 'sans-serif';
  return null;
}

/** True when the primary (first) family resolves to a distinct face; a user-added trailing
 * generic is deliberate fallback and plays no part. Never blocks without canvas support. */
export function fontStackAvailable(stack: string): boolean {
  const ctx = getMeasureCtx();
  if (!ctx) return true;
  const primary = primaryFamily(stack);
  const target = measuredWidth(ctx, `${PROBE_SIZE} ${primary}`);
  const bogus = measuredWidth(ctx, `${PROBE_SIZE} ${BOGUS_PROBE_FAMILY}`);
  return target !== bogus;
}

export interface FontChoice {
  /** A typeface name; for the `system` entry only a fallback, the pane shows a catalog label. */
  family: string;
  stack: string;
  system?: true;
}

// 15 named monospace stacks, macOS-first, each ending in `monospace` so an unresolved one still
// lands on a monospace face. --kira-font-family drives --kira-font-data.
export const FONT_CHOICES: readonly FontChoice[] = [
  { family: 'System monospace', stack: 'ui-monospace, Menlo, monospace', system: true },
  { family: 'Menlo', stack: 'Menlo, monospace' },
  { family: 'SF Mono', stack: "'SF Mono', Menlo, monospace" },
  { family: 'Monaco', stack: 'Monaco, monospace' },
  { family: 'Andale Mono', stack: "'Andale Mono', Menlo, monospace" },
  { family: 'PT Mono', stack: "'PT Mono', Menlo, monospace" },
  { family: 'Courier New', stack: "'Courier New', Courier, monospace" },
  { family: 'JetBrains Mono', stack: "'JetBrains Mono', Menlo, monospace" },
  { family: 'Fira Code', stack: "'Fira Code', Menlo, monospace" },
  { family: 'Source Code Pro', stack: "'Source Code Pro', Menlo, monospace" },
  { family: 'IBM Plex Mono', stack: "'IBM Plex Mono', Menlo, monospace" },
  { family: 'Cascadia Code', stack: "'Cascadia Code', Menlo, monospace" },
  { family: 'Hack', stack: 'Hack, Menlo, monospace' },
  { family: 'Inconsolata', stack: 'Inconsolata, Menlo, monospace' },
  { family: 'Roboto Mono', stack: "'Roboto Mono', Menlo, monospace" },
] as const;
