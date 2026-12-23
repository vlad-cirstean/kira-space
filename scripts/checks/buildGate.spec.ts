import { afterAll, describe, expect, test } from 'bun:test';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const gate = join(import.meta.dir, '..', 'build-gate.sh');
const root = mkdtempSync(join(tmpdir(), 'kira-gate-'));
const started: Array<{ kill(signal?: number): void }> = [];

afterAll(() => {
  for (const p of started) p.kill(9);
  rmSync(root, { recursive: true, force: true });
});

const { KIRA_BUILD_GATE: _held, ...clean } = process.env;

/** One gate directory per test, so cases cannot block each other. */
function scene() {
  const dir = mkdtempSync(join(root, 's-'));
  const run = (mode: 'batch' | 'build', script: string) => {
    const p = Bun.spawn(['sh', gate, mode, 'sh', '-c', script], {
      env: { ...clean, XDG_CACHE_HOME: dir },
      stderr: 'pipe',
    });
    started.push(p);
    return p;
  };
  /** Holds the gate until `release(name)`. */
  const hold = (mode: 'batch' | 'build', name: string) =>
    run(mode, `touch ${dir}/in.${name}; while [ ! -e ${dir}/go.${name} ]; do sleep 0.02; done`);
  const entered = (name: string) => existsSync(join(dir, `in.${name}`));
  const inside = async (name: string) => {
    while (!entered(name)) await Bun.sleep(5);
  };
  const release = (name: string) => writeFileSync(join(dir, `go.${name}`), '');
  return { run, hold, entered, inside, release };
}

/** The line a blocked call prints before it waits. */
async function waitLine(p: ReturnType<ReturnType<typeof scene>['run']>): Promise<string> {
  const reader = p.stderr.getReader();
  const { value } = await reader.read();
  reader.releaseLock();
  return new TextDecoder().decode(value);
}

describe('build-gate.sh', () => {
  test('two builds run together, a batch waits for both, a later build waits for the batch', async () => {
    const s = scene();
    const first = s.hold('build', 'first');
    const second = s.hold('build', 'second');
    await s.inside('first');
    await s.inside('second');

    const batch = s.hold('batch', 'batch');
    expect(await waitLine(batch)).toContain('batch waits');
    const third = s.hold('build', 'third');
    expect(await waitLine(third)).toContain('build waits');

    s.release('first');
    await first.exited;
    s.release('second');
    await second.exited;
    await s.inside('batch');
    expect(s.entered('third')).toBe(false);
    s.release('third');
    s.release('batch');
    expect(await batch.exited).toBe(0);
    expect(await third.exited).toBe(0);
  });

  test('a nested call passes', async () => {
    const s = scene();
    const nested = s.run('build', `sh ${gate} batch true`);
    expect(await nested.exited).toBe(0);
  });

  test('a killed holder frees the lock', async () => {
    const s = scene();
    const holder = s.hold('batch', 'holder');
    await s.inside('holder');
    holder.kill(9);
    await holder.exited;
    expect(await s.run('batch', 'true').exited).toBe(0);
  });

  test('the exit code of the command passes through', async () => {
    expect(await scene().run('build', 'exit 3').exited).toBe(3);
  });
});
