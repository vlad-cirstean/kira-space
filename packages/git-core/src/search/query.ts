export type SearchScope = 'commits' | 'refs' | 'both';

/**
 * The toggles and scope as the box holds them; `text` is raw input, escaped by `compileQuery` and
 * case-folded by the `i` flag.
 */
export interface SearchQuery {
  readonly text: string;
  readonly caseSensitive: boolean;
  readonly wholeWord: boolean;
  readonly regex: boolean;
  readonly scope: SearchScope;
}

/**
 * git's own floor for `rev-parse --disambiguate`: below it a hex query matches much of any
 * repository and buries real hits.
 */
export const MIN_SHA_PREFIX = 4;
const MAX_SHA_PREFIX = 40;

export type CompiledQuery =
  | { readonly kind: 'empty' }
  /** `message` is the runtime's own text with its constant `Invalid regular expression: `
   *  prefix stripped — shown inline under the box, never thrown. */
  | { readonly kind: 'invalid'; readonly message: string }
  | {
      readonly kind: 'ok';
      /**
       * The one RegExp every match uses. Never carries `g` or `y`: a stateful `lastIndex` shared
       * across ~100k `test()` calls is a correctness bug.
       */
      readonly pattern: RegExp;
      /** Set iff `text` is 4-40 hex digits, in any mode: the sha-prefix arm of the Commits
       *  scope. Lower-cased. */
      readonly shaPrefix: string | null;
    };

const REGEX_METACHARACTERS = /[.*+?^${}()|[\]\\]/g;

/** Escapes `.*+?^${}()|[]\` — and, deliberately, not `/` or `-`, which are literal outside a
 *  character class. */
export function escapeRegExp(text: string): string {
  return text.replace(REGEX_METACHARACTERS, '\\$&');
}

const HEX_PREFIX = new RegExp(`^[0-9a-fA-F]{${MIN_SHA_PREFIX},${MAX_SHA_PREFIX}}$`);
const INVALID_PREFIX = 'Invalid regular expression: ';
const WORD_EDGE = /\w/;

/**
 * Never throws: the only fallible call, `new RegExp`, sits in a `try`; the lookaround form is right
 * in more cases than `\b`.
 */
export function compileQuery(query: SearchQuery): CompiledQuery {
  const text = query.text;
  if (text.length === 0) return { kind: 'empty' };
  let source = query.regex ? text : escapeRegExp(text);
  if (query.wholeWord) {
    const first = text[0] as string;
    const last = text[text.length - 1] as string;
    const lead = !query.regex && WORD_EDGE.test(first) ? '\\b' : '(?<!\\w)';
    const trail = !query.regex && WORD_EDGE.test(last) ? '\\b' : '(?!\\w)';
    // The `(?:…)` wrapper is required: without it, `\bfoo|bar\b` binds the alternation wrong.
    source = `${lead}(?:${source})${trail}`;
  }
  try {
    const pattern = new RegExp(source, query.caseSensitive ? '' : 'i');
    return {
      kind: 'ok',
      pattern,
      shaPrefix: HEX_PREFIX.test(text) ? text.toLowerCase() : null,
    };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return {
      kind: 'invalid',
      message: message.startsWith(INVALID_PREFIX) ? message.slice(INVALID_PREFIX.length) : message,
    };
  }
}
