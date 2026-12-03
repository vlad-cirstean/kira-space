// Typing a bracket/quote over a selection wraps it, for plain inputs (Monaco does this in editors).
const WRAP_PAIRS: Record<string, string> = {
  '(': ')',
  '[': ']',
  '{': '}',
  "'": "'",
  '"': '"',
  '`': '`',
};

/** Keydown listener for text inputs: wraps the selection in the typed pair and dispatches a
 * real `input` event so v-model sees it. */
export function wrapSelectionOnType(e: KeyboardEvent): void {
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const close = WRAP_PAIRS[e.key];
  if (!close) return;
  const el = e.target;
  if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return;
  const start = el.selectionStart;
  const end = el.selectionEnd;
  if (start === null || end === null || start === end) return;
  // Select All then retype means replace, not wrap (see editor/wrapSelection.ts).
  if (start === 0 && end === el.value.length) return;

  e.preventDefault();
  const value = el.value;
  el.value = `${value.slice(0, start)}${e.key}${value.slice(start, end)}${close}${value.slice(end)}`;
  el.selectionStart = start + 1;
  el.selectionEnd = end + 1;
  el.dispatchEvent(new Event('input', { bubbles: true }));
}

// A quote is its own closer, so one entry per distinct closing character.
const CLOSERS = new Set(Object.values(WRAP_PAIRS));

/** Keydown listener: an opener inserts the pair, a closer before an identical one steps over
 * it (checked first), Backspace in `{|}` deletes both. IME composition bails out. */
export function autoClosePairsOnType(e: KeyboardEvent): void {
  if (e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;
  const el = e.target;
  if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return;
  const start = el.selectionStart;
  const end = el.selectionEnd;
  // Collapsed-caret rules only; a real selection is wrapSelectionOnType's.
  if (start === null || end === null || start !== end) return;

  if (e.key === 'Backspace') {
    if (start === 0) return;
    const before = el.value[start - 1];
    const after = el.value[start];
    if (WRAP_PAIRS[before] !== after) return;
    e.preventDefault();
    const value = el.value;
    el.value = value.slice(0, start - 1) + value.slice(start + 1);
    el.selectionStart = start - 1;
    el.selectionEnd = start - 1;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    return;
  }

  if (CLOSERS.has(e.key) && el.value[start] === e.key) {
    // No 'input' event: the value is unchanged, only the caret moves.
    e.preventDefault();
    el.selectionStart = start + 1;
    el.selectionEnd = start + 1;
    return;
  }

  const close = WRAP_PAIRS[e.key];
  if (!close) return;
  e.preventDefault();
  const value = el.value;
  el.value = `${value.slice(0, start)}${e.key}${close}${value.slice(start)}`;
  el.selectionStart = start + 1;
  el.selectionEnd = start + 1;
  el.dispatchEvent(new Event('input', { bubbles: true }));
}
