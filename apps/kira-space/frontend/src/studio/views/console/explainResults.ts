import type { Plan as QueryPlan } from '@bindings-internal/queryplan/models.js';

// Plan-result sibling of resultPages.ts `pages`: a plan is not a `Page`, so it has its own store. `statement` is the explained text for the result header.
export interface ExplainResult {
  plan: QueryPlan;
  statement: string;
  // Threshold the plan's verdict used: the connection's own or the app default.
  thresholdRows: number;
}

const results = new Map<string, ExplainResult>();

export function setPlan(key: string, result: ExplainResult): void {
  results.set(key, result);
}

export function getPlan(key: string): ExplainResult | undefined {
  return results.get(key);
}

/** Mirrors resultPages.ts `drop`; state.ts `releaseResult` calls it for every closed result, a no-op for a `kind: 'page'` result. */
export function dropPlan(key: string): void {
  results.delete(key);
}

/** Playwright-only (`window.__kiraRetention`): this map has no size limit or per-tab drop, so leak detection needs it. */
export function planCount(): number {
  return results.size;
}
