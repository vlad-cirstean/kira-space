import type { Plan as QueryPlan } from '@bindings-internal/queryplan/models.js';

// Plan-result sibling of resultPages.ts's `pages`: a plan is not a `Page`, so it gets its own store. `statement` is
// the explained text, kept for the result header.
export interface ExplainResult {
  plan: QueryPlan;
  statement: string;
  // The threshold the plan's verdict was computed with: the connection's own or the app default.
  thresholdRows: number;
}

const results = new Map<string, ExplainResult>();

export function setPlan(key: string, result: ExplainResult): void {
  results.set(key, result);
}

export function getPlan(key: string): ExplainResult | undefined {
  return results.get(key);
}

/** Mirrors resultPages.ts's `drop` — called unconditionally by state.ts's `releaseResult` for
 *  every closed result, a harmless no-op for a `kind: 'page'` result that was never in this map. */
export function dropPlan(key: string): void {
  results.delete(key);
}

/** Playwright-only (`window.__kiraRetention`): this module-level map has no size limit or per-tab drop, so leak
 *  detection needs it. */
export function planCount(): number {
  return results.size;
}
