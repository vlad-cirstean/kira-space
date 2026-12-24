// Differences kept on purpose, one section per area. A row names what it covers and why; one that
// matches nothing any more fails the run.

export interface Accepted {
  state?: RegExp;
  testid?: RegExp;
  text?: RegExp;
  /** The web value. */
  web?: RegExp;
  prop: RegExp;
  reason: string;
}

export const ACCEPTED: Accepted[] = [
  // Data.
  {
    state: /^data-view--/,
    prop: /^text colour$/,
    web: /#778899|#ff1bff/,
    reason: "Monaco's vs-dark default token colours; GPUI keeps the app's own",
  },
  // Git.
  // Agents.
  // API and variables.
  // Operations and special windows.
  // Shell.
];
