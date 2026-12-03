import type { RangeHighlight } from '@workbench/editor/ranges';
import { REGEX_SCAN_TEXT_CAP } from '../views/shared/page/scan';
import { compileSearchPattern, type SearchPatternOptions } from './searchPattern';

// Own find (not @codemirror/search) for toolbar chrome and `--kira-search-match` tokens; feeds
// rangeHighlightPlugin.

/** All-false options give a case-insensitive substring walk. */
export type FindOptions = SearchPatternOptions;

/** Defaults for consumers whose find bar is not mounted yet. */
export const DEFAULT_FIND_OPTIONS: FindOptions = {
  matchCase: false,
  wholeWord: false,
  regex: false,
};

interface MatchPosition {
  from: number;
  to: number;
}

// One keystroke walks the same immutable `doc` 4-5 times; a tiny bounded cache keeps one walk per
// document.
const POSITION_CACHE_SIZE = 4;
const positionCache: { key: string; doc: string; positions: MatchPosition[] }[] = [];

/** Options half of the cache key; `doc` compares by reference, never concatenated into a key. */
function optionsKey(query: string, o: FindOptions): string {
  return `${o.matchCase ? 1 : 0}${o.wholeWord ? 1 : 0}${o.regex ? 1 : 0}\0${query}`;
}

function matchPositions(doc: string, query: string, o: FindOptions): readonly MatchPosition[] {
  const key = optionsKey(query, o);
  const cached = positionCache.find((e) => e.doc === doc && e.key === key);
  if (cached) return cached.positions;

  const positions: MatchPosition[] = [];
  let pattern: RegExp;
  try {
    pattern = compileSearchPattern(query, o);
  } catch {
    // In-progress regex like `[` yields zero matches and marks the input invalid; not cached.
    return positions;
  }
  // User regex runs on foreign bodies; `(a+)+$` blocked the main thread (ReDoS, see
  // REGEX_SCAN_TEXT_CAP in scan.ts). Only regex mode truncates; offsets stay valid.
  const scanned =
    o.regex && doc.length > REGEX_SCAN_TEXT_CAP ? doc.slice(0, REGEX_SCAN_TEXT_CAP) : doc;
  pattern.lastIndex = 0;
  for (let m = pattern.exec(scanned); m !== null; m = pattern.exec(scanned)) {
    // Zero-width match (`x*`) would never advance lastIndex.
    if (m[0] === '') {
      pattern.lastIndex += 1;
      continue;
    }
    positions.push({ from: m.index, to: m.index + m[0].length });
  }

  positionCache.push({ key, doc, positions });
  if (positionCache.length > POSITION_CACHE_SIZE) positionCache.shift();
  return positions;
}

/** True when `query` cannot compile under `options` (regex only). */
export function findQueryIsInvalid(
  query: string,
  options: FindOptions = DEFAULT_FIND_OPTIONS,
): boolean {
  if (!query || !options.regex) return false;
  try {
    compileSearchPattern(query, options);
    return false;
  } catch {
    return true;
  }
}

/**
 * Ranges of every `query` match in `doc`; empty or uncompilable gives `[]`. `currentIndex` gets
 * `'kira-ed-find-match-current'`.
 */
export function findRanges(
  doc: string,
  query: string,
  currentIndex?: number,
  options: FindOptions = DEFAULT_FIND_OPTIONS,
): readonly RangeHighlight[] {
  if (!query) return [];
  return matchPositions(doc, query, options).map((p, index) => ({
    from: p.from,
    to: p.to,
    class: index === currentIndex ? 'kira-ed-find-match-current' : 'kira-ed-find-match',
  }));
}
