// RS.1 status tones. Badge, tone text and StatusDot read the same key.
export type StatusTone = 'ok' | 'warn' | 'error' | 'info' | 'neutral';
export const TONE_TEXT: Record<StatusTone, string> = {
  ok: 'text-ok',
  warn: 'text-warn',
  error: 'text-error',
  info: 'text-info',
  neutral: 'text-muted-foreground',
};
// Glyph that leads a note or risk line of each tone.
export const TONE_GLYPH: Record<StatusTone, string> = {
  ok: 'pass',
  warn: 'warning',
  error: 'error',
  info: 'info',
  neutral: 'info',
};
