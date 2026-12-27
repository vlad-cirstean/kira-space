/** Nearest-rank percentile: the smallest sample with at least p% of samples at or below it. */
export function percentileNearestRank(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.max(0, Math.ceil((p / 100) * sorted.length) - 1)];
}

export interface ScrollResponseDeltas {
  workDeltas: number[];
  /** Synchronous trigger to MutationObserver callback. */
  e2eDeltas: number[];
}

export interface SustainedScrollResult {
  velocity: number;
  uncoveredPx: number[];
}
