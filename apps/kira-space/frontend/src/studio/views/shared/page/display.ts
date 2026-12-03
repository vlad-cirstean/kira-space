// Display only; editor, copy, search, export keep full text. WebKit shapes whole nowrap runs even
// clipped, so 64 KiB cells freeze rendering.
export const CELL_DISPLAY_CHARS = 2_000;

export function displayText(text: string): string {
  return text.length > CELL_DISPLAY_CHARS ? `${text.slice(0, CELL_DISPLAY_CHARS)}…` : text;
}
