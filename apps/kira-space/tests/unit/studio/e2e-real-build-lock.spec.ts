import { describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, rm, utimes, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { acquireBuildLock, isLockStale } from '@workbench/testing/e2eReal';

async function withTempLockDir(fn: (lockPath: string) => Promise<void>): Promise<void> {
  const dir = await mkdtemp(join(tmpdir(), 'e2e-real-lock-'));
  try {
    await fn(join(dir, '.e2e-real-build.lock'));
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

describe('testing/e2eReal.ts — build lock stale recovery (F10)', () => {
  test('no lock file at all is never stale (nothing to reclaim)', async () => {
    await withTempLockDir(async (lockPath) => {
      expect(await isLockStale(lockPath)).toBe(false);
    });
  });

  test('a fresh lock owned by this (definitely alive) process is not stale', async () => {
    await withTempLockDir(async (lockPath) => {
      await writeFile(lockPath, String(process.pid));
      expect(await isLockStale(lockPath)).toBe(false);
    });
  });

  test('a lock naming a dead pid is stale, even if fresh', async () => {
    await withTempLockDir(async (lockPath) => {
      await writeFile(lockPath, '999999999');
      expect(await isLockStale(lockPath)).toBe(true);
    });
  });

  test('an old lock is stale regardless of its own pid looking alive', async () => {
    await withTempLockDir(async (lockPath) => {
      await writeFile(lockPath, String(process.pid));
      const old = new Date(Date.now() - 60 * 60 * 1000); // 1 hour old, past staleLockAgeMs.
      await utimes(lockPath, old, old);
      expect(await isLockStale(lockPath)).toBe(true);
    });
  });

  test('acquireBuildLock reclaims a stale lock instead of hanging forever', async () => {
    await withTempLockDir(async (lockPath) => {
      await writeFile(lockPath, '999999999'); // a dead owner — immediately reclaimable.
      const release = await acquireBuildLock(lockPath);
      // The reclaimed lock file must now be owned by this process, not the dead pid it replaced.
      expect(await readFile(lockPath, 'utf8')).toBe(String(process.pid));
      await release();
      expect(await isLockStale(lockPath)).toBe(false); // gone entirely, not just no longer stale.
    });
  });
});
