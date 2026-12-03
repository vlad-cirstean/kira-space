import { describe, expect, test } from 'bun:test';
import { measureAbsoluteDateWidth } from './dateFormat.ts';

describe('measureAbsoluteDateWidth — G21 D6b', () => {
  /** bun:test has no DOM, so this asserts the `0` fallback; the real measurement and `Math.max(152,
   * ...)` floor are covered elsewhere. */
  test('returns 0 in an environment with no canvas — the safe fallback CommitGrid.vue floors', () => {
    expect(typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined').toBe(true);
    expect(measureAbsoluteDateWidth('13px sans-serif')).toBe(0);
  });
});
