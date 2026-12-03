// Pure helpers behind AutocompleteField.vue, no Vue.

/** `insert` defaults to `label`; they differ when the insertion needs quoting or a trailing
 * token. */
export interface Completion {
  label: string;
  insert?: string;
  detail?: string;
  icon?: string;
  /** Where the caret lands, counted from the end of `insert`; 0 is the end. A BSON constructor
   * uses 2, landing between the quotes. */
  caretOffsetFromEnd?: number;
}

// Identifier-ish characters ending at the caret; one rule for every surface.
const WORD_CHAR_RE = /[A-Za-z0-9_$.]/;

export function tokenAt(text: string, caret: number): { from: number; to: number; word: string } {
  let from = caret;
  while (from > 0 && WORD_CHAR_RE.test(text[from - 1])) from--;
  return { from, to: caret, word: text.slice(from, caret) };
}

// Whole field as the token: tokenAt has no `-`, so `Content-T` would tokenize as `T` and accepting
// would yield `Content-Content-Type`.
export function wholeFieldToken(
  text: string,
  _caret: number,
): { from: number; to: number; word: string } {
  return { from: 0, to: text.length, word: text.trim() };
}

// The run after the nearest unclosed `{{`, else `null`; after a `|`, past the last `|`, so a
// transform never overwrites the variable.
export function templateToken(
  text: string,
  caret: number,
): { from: number; to: number; word: string } | null {
  const before = text.slice(0, caret);
  const open = before.lastIndexOf('{{');
  if (open === -1) return null;
  const closedBeforeCaret = before.indexOf('}}', open + 2) !== -1;
  if (closedBeforeCaret) return null;
  const lastPipe = before.lastIndexOf('|');
  let from = open + 2;
  if (lastPipe > open) {
    const afterPipe = before.slice(lastPipe + 1);
    from = lastPipe + 1 + (afterPipe.length - afterPipe.trimStart().length);
  }
  return { from, to: caret, word: text.slice(from, caret) };
}

const IDENT_RE = /[A-Za-z0-9_]/;

function identStart(text: string, caret: number): number {
  let from = caret;
  while (from > 0 && IDENT_RE.test(text[from - 1] ?? '')) from--;
  return from;
}

// An identifier run right after `{` ending at the caret; anything between makes it null, so prose
// braces never suggest.
export function braceToken(
  text: string,
  caret: number,
): { from: number; to: number; word: string } | null {
  const from = identStart(text, caret);
  if (text[from - 1] !== '{') return null;
  return { from, to: caret, word: text.slice(from, caret) };
}

export function envToken(
  text: string,
  caret: number,
): { from: number; to: number; word: string } | null {
  const from = identStart(text, caret);
  const lead = text[from - 1] === '{' ? from - 2 : from - 1;
  if (lead < 0 || text[lead] !== '$') return null;
  return { from, to: caret, word: text.slice(from, caret) };
}

// A wider list is a scrollbar nobody reads; also Ctrl+Space's cap.
export const MAX_VISIBLE = 12;

// Exact-prefix matches first (stable), then substring; a prefix is what someone typing an
// identifier's start wants.
export function rankCandidates(candidates: readonly Completion[], word: string): Completion[] {
  const w = word.toLowerCase();
  if (!w) return [];
  const starts: Completion[] = [];
  const contains: Completion[] = [];
  for (const c of candidates) {
    const label = c.label.toLowerCase();
    if (label === w) continue; // already typed in full — nothing to suggest
    if (label.startsWith(w)) starts.push(c);
    else if (label.includes(w)) contains.push(c);
  }
  return [...starts, ...contains].slice(0, MAX_VISIBLE);
}
