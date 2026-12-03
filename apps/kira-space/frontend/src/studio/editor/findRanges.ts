import type { RangeHighlight } from '@workbench/editor/ranges';
import { REGEX_SCAN_TEXT_CAP } from '../views/shared/page/scan';
import { compileSearchPattern, type SearchPatternOptions } from './searchPattern';

// The find bar's own find, not @codemirror/search (the need is the toolbar chrome and `--kira-search-match` tokens).
// Returns ranges for rangeHighlightPlugin; options compile via `compileSearchPattern` in `editor/searchPattern.ts`.

/** All-false options give a case-insensitive substring walk. */
export type FindOptions = SearchPatternOptions;

/** Shared defaults for consumers whose find bar is not mounted yet. */
export const DEFAULT_FIND_OPTIONS: FindOptions = {
  matchCase: false,
  wholeWord: false,
  regex: false,
};

interface MatchPosition {
  from: number;
  to: number;
}

// One keystroke re-walks the same immutable `doc` 4-5 times (matchCounts, scrollToCurrent, highlighters);
// matches never change between calls, only `currentIndex`, so a tiny bounded cache keeps one walk per document.
const POSITION_CACHE_SIZE = 4;
const positionCache: { key: string; doc: string; positions: MatchPosition[] }[] = [];

/** Options half of the cache key; `doc` is compared by reference so a large document is never concatenated into a key. */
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
    // An in-progress regex such as `[` is normal while typing: zero matches, the bar marks its input invalid.
    // Not cached: the next keystroke usually makes it valid.
    return positions;
  }
  // A user regex runs on bodies this app does not control; `(a+)+$` blocked the main thread (ReDoS, see REGEX_SCAN_TEXT_CAP in scan.ts).
  // Only regex mode truncates; `scanned` is a prefix of `doc`, so offsets stay valid.
  const scanned =
    o.regex && doc.length > REGEX_SCAN_TEXT_CAP ? doc.slice(0, REGEX_SCAN_TEXT_CAP) : doc;
  pattern.lastIndex = 0;
  for (let m = pattern.exec(scanned); m !== null; m = pattern.exec(scanned)) {
    // A zero-width match (`x*`) would never advance lastIndex; same guard as scan.ts.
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

/** True when `query` cannot compile under `options`; only possible with `regex` on. */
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

/** Ranges of every `query` match in `doc`; empty or uncompilable query gives `[]`.
 * `currentIndex` (0-based, this document only) gets `'kira-ed-find-match-current'`. */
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
