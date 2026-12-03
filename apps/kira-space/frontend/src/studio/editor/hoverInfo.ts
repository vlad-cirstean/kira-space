// `editor/hover.ts`'s other export, `buildHoverSource`, only adapted a pure `(doc, pos) => info`
// lookup to `@codemirror/view`; `MonacoHost.vue`'s hover provider takes a lookup of this shape
// directly. Both call sites (`sqlHover.ts`, `api/state/variableCompletion.ts`) use only these two
// exports.
export interface ConsoleHoverInfo {
  from: number;
  to: number;
  /** Rendered as separate lines, plain text — no markdown renderer, no new primitive. Every
   *  existing caller (sqlHover.ts) uses this alone: line 0 as a title, the rest as a monospace
   *  detail/description list, all in one visual register — unaffected by `value` below. */
  lines: string[];
  /** The {{variable}} hover's value, kept apart from its explanation. Optional; when set, it is the
   *  one thing in the tooltip meant to be read as data: pre-wrapped, in its own inset block, with
   *  `lines` rendered beneath as a muted caption (MonacoHost.vue).
   *  variableCompletion.ts's `hoverAt` supplies a resolved value here, pretty-printed with
   *  `prettyJson` when it parses as JSON, and puts "environment variable", a transform chain, etc.
   *  in `lines`. */
  value?: string;
}

// A resolved variable's value is arbitrary text, sometimes a JSON fragment. Re-indent it when it
// parses as JSON; anything else (a URL, a token, prose) is shown verbatim.
// MonacoHost.vue renders every `lines` entry as Markdown (`supportHtml: false` blocks raw HTML, not
// Markdown). `lines` carries database content this app does not control (names, `COMMENT ON
// COLUMN` text, variable values), so a comment `[docs](https://…)` became a link and `_x_` names
// rendered italic. Backslash-escapes every Markdown syntax token, as VS Code's
// `escapeMarkdownSyntaxTokens` does, including the backslash itself so a literal backslash cannot
// combine with the next escape.
const MARKDOWN_SYNTAX_TOKENS = /[\\`*_{}[\]()#+\-.!|<>~]/g;

export function escapeMarkdownSyntaxTokens(text: string): string {
  return text.replace(MARKDOWN_SYNTAX_TOKENS, '\\$&');
}

// A fixed triple-backtick fence let a value containing its own triple backtick close the fence
// early. CommonMark: the fence must be longer than the longest backtick run inside (and at least 3).
export function fenceMarkdownValue(value: string): string {
  const runs = value.match(/`+/g) ?? [];
  const longestRun = runs.reduce((max, run) => Math.max(max, run.length), 0);
  const fence = '`'.repeat(Math.max(3, longestRun + 1));
  return `${fence}\n${value}\n${fence}`;
}
