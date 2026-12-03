// Pure `(doc, pos) => info` lookup shape that MonacoHost.vue's hover provider takes; used by `sqlHover.ts` and `api/state/variableCompletion.ts`.
export interface ConsoleHoverInfo {
  from: number;
  to: number;
  /** Plain-text lines: line 0 is the title, the rest a monospace detail list. Independent of `value`. */
  lines: string[];
  /** The {{variable}} hover value, apart from its explanation: pre-wrapped in its own inset block, `lines` below as a muted caption (MonacoHost.vue).
   * variableCompletion.ts `hoverAt` fills it, pretty-printed when it parses as JSON. */
  value?: string;
}

// MonacoHost.vue renders `lines` as Markdown over uncontrolled database content (`[docs](https://…)` became a link),
// so escape every syntax token, backslash included, as VS Code `escapeMarkdownSyntaxTokens` does.
const MARKDOWN_SYNTAX_TOKENS = /[\\`*_{}[\]()#+\-.!|<>~]/g;

export function escapeMarkdownSyntaxTokens(text: string): string {
  return text.replace(MARKDOWN_SYNTAX_TOKENS, '\\$&');
}

// A fixed triple-backtick fence let a value containing triple backticks close it early; CommonMark needs a fence longer than the longest inner run (minimum 3).
export function fenceMarkdownValue(value: string): string {
  const runs = value.match(/`+/g) ?? [];
  const longestRun = runs.reduce((max, run) => Math.max(max, run.length), 0);
  const fence = '`'.repeat(Math.max(3, longestRun + 1));
  return `${fence}\n${value}\n${fence}`;
}
