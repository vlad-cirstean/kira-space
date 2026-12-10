import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../frontend/src/state/pinia';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/studio/bridge/control');
restoreAfterEach(control);
const { provideEnvironments } = await import('../../../frontend/src/environments/seam');
provideEnvironments();
const { useVariableSetStore } = await import('@workbench/environments/variableSet');

const variableSetStore = useVariableSetStore();

function withCapturedTimeout<T>(run: (fire: () => void) => Promise<T>): Promise<T> {
  const realSetTimeout = globalThis.setTimeout;
  let captured: { fn: () => void; ms: number } | null = null;
  // Only the minutes-long reveal grace is captured; any other timer in the window runs for real.
  (globalThis as { setTimeout: typeof setTimeout }).setTimeout = ((
    fn: () => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    if ((ms ?? 0) < 60_000) return realSetTimeout(fn, ms, ...rest);
    captured = { fn, ms: ms as number };
    return 0 as unknown as ReturnType<typeof setTimeout>;
  }) as typeof setTimeout;
  const fire = () => {
    if (!captured) throw new Error('setTimeout was never called');
    captured.fn();
  };
  return run(fire).finally(() => {
    globalThis.setTimeout = realSetTimeout;
  });
}

describe('revealVariable grace-window expiry (finding 5)', () => {
  test('a revealed value is scheduled for re-masking at (roughly) the 5-minute auth grace', async () => {
    variableSetStore.clearRevealed();
    (control as unknown as { variablesReveal: typeof control.variablesReveal }).variablesReveal =
      async () => ({ outcome: 'revealed', value: 'sk_live_super_secret', error: null });

    await withCapturedTimeout(async (fire) => {
      const value = await variableSetStore.revealVariable('var-1', () => {});
      expect(value).toBe('sk_live_super_secret');
      expect(variableSetStore.revealedValues['var-1']).toBe('sk_live_super_secret');

      fire();

      expect(variableSetStore.revealedValues['var-1']).toBeUndefined();
    });
  });

  test('clearRevealed cancels a still-pending expiry timer', async () => {
    variableSetStore.clearRevealed();
    (control as unknown as { variablesReveal: typeof control.variablesReveal }).variablesReveal =
      async () => ({ outcome: 'revealed', value: 'sk_live_super_secret', error: null });

    let cleared = 0;
    const realClearTimeout = globalThis.clearTimeout;
    (globalThis as { clearTimeout: typeof clearTimeout }).clearTimeout = ((
      id: Parameters<typeof clearTimeout>[0],
    ) => {
      cleared += 1;
      return realClearTimeout(id);
    }) as typeof clearTimeout;

    try {
      await variableSetStore.revealVariable('var-2', () => {});
      expect(variableSetStore.revealedValues['var-2']).toBe('sk_live_super_secret');
      variableSetStore.clearRevealed();
      expect(variableSetStore.revealedValues['var-2']).toBeUndefined();
      expect(cleared).toBeGreaterThan(0);
    } finally {
      globalThis.clearTimeout = realClearTimeout;
    }
  });
});
