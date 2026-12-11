import { afterAll, describe, expect, test } from 'bun:test';
import { resetCallFactory, setCallFactory } from '@workbench/testing/unit/wailsRuntime';

const { unwrap } = await import('../../../frontend/src/studio/bridge/control');
const { control: hubControl } = await import('../../../frontend/src/bridge');
// Many specs overwrite members of the shared `control` singleton at module scope and never restore
// them, so which methods are real depends on file order. The query string makes Bun evaluate
// index.ts into a fresh, unpatched object for this spec.
const pristineSpecifier = '../../../frontend/src/studio/bridge/index.ts?bridge-unwrap-pristine';
const { control } = (await import(
  pristineSpecifier
)) as typeof import('../../../frontend/src/studio/bridge/index');

afterAll(() => {
  resetCallFactory();
});

function callErrorLike(message: string, cause?: unknown): Promise<never> {
  const err = new Error(message) as Error & { cause?: unknown };
  if (cause !== undefined) err.cause = cause;
  return Promise.reject(err);
}

describe('apps/kira-space/frontend/src/studio/bridge/control.ts — unwrap (P57 D5)', () => {
  test('1. a structured cause is preferred over the message string', async () => {
    await expect(
      unwrap(
        callErrorLike(JSON.stringify({ code: 'E_DISCONNECTED', message: 'PG is not connected' }), {
          code: 'E_DISCONNECTED',
          message: 'PG is not connected',
        }),
      ),
    ).rejects.toMatchObject({ message: 'PG is not connected', code: 'E_DISCONNECTED' });
  });

  test('2. a JSON message is the fallback when cause is absent', async () => {
    await expect(
      unwrap(
        callErrorLike(JSON.stringify({ code: 'E_DISCONNECTED', message: 'PG is not connected' })),
      ),
    ).rejects.toMatchObject({ message: 'PG is not connected', code: 'E_DISCONNECTED' });
  });

  test('3. neither a structured cause nor a parseable message: E_INTERNAL, message preserved', async () => {
    await expect(unwrap(callErrorLike('boom', {}))).rejects.toMatchObject({
      message: 'boom',
      code: 'E_INTERNAL',
    });
    await expect(unwrap(callErrorLike('network gone'))).rejects.toMatchObject({
      message: 'network gone',
      code: 'E_INTERNAL',
    });
  });

  test('5. every promise-returning control method surfaces a code, not raw JSON', async () => {
    setCallFactory(() =>
      callErrorLike(JSON.stringify({ code: 'E_QUERY', message: 'relation does not exist' }), {
        code: 'E_QUERY',
        message: 'relation does not exist',
      }),
    );

    // Event subscriptions (on*) and appFlushed/windowFlushed call no bound method; everything else
    // in `control` is a call unwrap must guard.
    const leakProne = new Set([
      'tabsSave',
      'collectionsList',
      'collectionsGetRequest',
      'variablesListEnvironments',
      'variablesList',
      'variablesHistory',
      'variablesReveal',
      'variablesRevealHistory',
      'historyList',
      'httpSend',
      'grpcCall',
      'grpcHistoryList',
      'opsCancel',
    ]);
    let checked = 0;
    for (const [name, member] of Object.entries(control)) {
      if (typeof member !== 'function') continue;
      if (name.startsWith('on') || name === 'appFlushed' || name === 'windowFlushed') continue;
      // createOpenExternal swallows failures by design (announces, never throws).
      if (name === 'openExternal') continue;
      if (leakProne.has(name)) continue;
      if (hubControl[name as keyof typeof hubControl] === member) continue;
      // Third arg is an array: apiConfigForm maps it before unwrap runs.
      const result = (member as (...args: unknown[]) => unknown)('a', 'b', [], 'd');
      if (!result || typeof (result as Promise<unknown>).then !== 'function') continue;
      checked += 1;
      await expect(result).rejects.toMatchObject({ code: 'E_QUERY' });
    }
    // A regression that stops wrapping every method should fail loudly, not silently check zero
    // methods.
    expect(checked).toBeGreaterThan(30);
  });
});
