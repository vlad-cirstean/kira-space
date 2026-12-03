// hydrateOps subscribed to onOpUpdate only after the opsRecent snapshot resolved, so an op that
// started and finished in that gap stayed 'running' forever. Fake OpLogControl, one Pinia per test.
import { describe, expect, test } from 'bun:test';
import type { OpLogRecord } from '@shared/domain/ops';
import { createPinia, setActivePinia } from 'pinia';
import { deferred } from '../testing/unit/async';
import { createOpLogStore, type OpLogControl } from './createOpLogStore';

function record(partial: Partial<OpLogRecord> & Pick<OpLogRecord, 'id' | 'status'>): OpLogRecord {
  return {
    startedAt: new Date().toISOString(),
    durationMs: null,
    kind: 'read',
    command: null,
    error: null,
    ...partial,
  };
}

function useTestStore(control: OpLogControl<OpLogRecord>) {
  setActivePinia(createPinia());
  return createOpLogStore<OpLogRecord>({ control })();
}

describe('createOpLogStore hydrateOps subscribe/snapshot race (F7)', () => {
  test('an op that starts and finishes between subscribe and snapshot is not stuck running', async () => {
    const snapshotGate = deferred<OpLogRecord[]>();
    let deliver: (r: OpLogRecord) => void = () => {};
    const opsStore = useTestStore({
      recent: () => snapshotGate.promise,
      onUpdate: (cb) => {
        deliver = cb;
        return () => {};
      },
      cancel: async () => {},
    });

    const hydrating = opsStore.hydrateOps();
    expect(opsStore.hydrated).toBe(false);

    // Snapshot still in flight: the gap the old code had no subscription for. Deliver a start then
    // a finish for an op the snapshot never saw.
    deliver(record({ id: 'op-race', status: 'running' }));
    deliver(record({ id: 'op-race', status: 'ok', durationMs: 5 }));

    // The snapshot resolves without op-race (its DB read ran before it started).
    snapshotGate.resolve([record({ id: 'seed', status: 'ok', durationMs: 1 })]);
    await hydrating;
    expect(opsStore.hydrated).toBe(true);

    const stored = opsStore.records.find((r) => r.id === 'op-race');
    expect(stored?.status).toBe('ok');
    expect(stored?.durationMs).toBe(5);
    expect(opsStore.runningCount).toBe(0);
  });

  test('a snapshot row finished in the same gap replaces the stale running row from the snapshot', async () => {
    const snapshotGate = deferred<OpLogRecord[]>();
    let deliver: (r: OpLogRecord) => void = () => {};
    const opsStore = useTestStore({
      recent: () => snapshotGate.promise,
      onUpdate: (cb) => {
        deliver = cb;
        return () => {};
      },
      cancel: async () => {},
    });

    const hydrating = opsStore.hydrateOps();

    // op-2 is 'running' in the snapshot about to return but finishes before it settles.
    deliver(record({ id: 'op-2', status: 'ok', durationMs: 9 }));
    snapshotGate.resolve([record({ id: 'op-2', status: 'running' })]);
    await hydrating;

    const stored = opsStore.records.find((r) => r.id === 'op-2');
    expect(stored?.status).toBe('ok');
    expect(opsStore.runningCount).toBe(0);
  });

  test('a rejected snapshot keeps buffered updates and lets later updates apply', async () => {
    const snapshotGate = deferred<OpLogRecord[]>();
    let deliver: (r: OpLogRecord) => void = () => {};
    const opsStore = useTestStore({
      recent: () => snapshotGate.promise,
      onUpdate: (cb) => {
        deliver = cb;
        return () => {};
      },
      cancel: async () => {},
    });

    const hydrating = opsStore.hydrateOps();
    deliver(record({ id: 'op-buffered', status: 'running' }));
    snapshotGate.reject(new Error('bridge down'));
    await expect(hydrating).rejects.toThrow('bridge down');
    expect(opsStore.hydrated).toBe(true);

    expect(opsStore.records.map((r) => r.id)).toEqual(['op-buffered']);
    deliver(record({ id: 'op-buffered', status: 'ok', durationMs: 3 }));
    deliver(record({ id: 'op-later', status: 'running' }));
    expect(opsStore.records.map((r) => `${r.id}:${r.status}`)).toEqual([
      'op-later:running',
      'op-buffered:ok',
    ]);
  });
});
