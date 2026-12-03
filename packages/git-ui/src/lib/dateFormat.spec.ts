import { describe, expect, test } from 'bun:test';
import { measureAbsoluteDateWidth } from './dateFormat.ts';

describe('measureAbsoluteDateWidth — G21 D6b', () => {
  /** bun:test has no DOM (`document`, `OffscreenCanvas`), so this asserts the documented `0` fallback; the real
   *  measurement and the `Math.max(152, ...)` floor are covered by `graph-columns.spec.ts`. */
  test('returns 0 in an environment with no canvas — the safe fallback CommitGrid.vue floors', () => {
    expect(typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined').toBe(true);
    expect(measureAbsoluteDateWidth('13px sans-serif')).toBe(0);
  });
});
