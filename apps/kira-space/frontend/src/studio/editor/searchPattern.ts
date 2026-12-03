// The one place "text plus three toggles" becomes a RegExp. Lives in `editor/`, below `views/`: a find bar importing the grid's scanner would invert the layering.

/** The three independent toggles every search surface offers. */
export interface SearchPatternOptions {
  matchCase: boolean;
  wholeWord: boolean;
  regex: boolean;
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** Throws SyntaxError synchronously for an invalid regex, before any scan: callers surface it (data views' toolbar) or treat it as zero matches (find bar, where a half-typed `[` is normal). */
export function compileSearchPattern(text: string, o: SearchPatternOptions): RegExp {
  const flags = o.matchCase ? 'g' : 'gi';
  return o.regex
    ? new RegExp(text, flags)
    : new RegExp(o.wholeWord ? `\\b${escapeRegExp(text)}\\b` : escapeRegExp(text), flags);
}
