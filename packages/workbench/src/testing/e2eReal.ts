import { open, readFile, rm, stat } from 'node:fs/promises';
import { createServer } from 'node:net';
import { resolve } from 'node:path';
import { newUuid } from '@shared/ids';

// Shared by the tests/e2e-real fixtures: a `-tags server` Go backend built under one lock, on a
// free loopback port.

const ROOT_DIR = resolve(__dirname, '../../../..');
// Serializes build writes across worker processes; each fixture's in-module memo only dedupes
// within one.
const LOCK_PATH = resolve(ROOT_DIR, '.e2e-real-build.lock');

// Age backstop: reclaim a lock this old even if its owner PID looks alive.
const staleLockAgeMs = 10 * 60 * 1000; // 10 minutes
// Hard ceiling on acquireBuildLock's wait: a loud failure instead of hanging on a killed run's lock
// file.
const acquireLockTimeoutMs = 15 * 60 * 1000; // 15 minutes

/** ESRCH means dead; EPERM alive but not ours; anything else assumes alive, so a live lock is
 * never reclaimed. */
function processIsDead(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return false;
  } catch (err) {
    return (err as NodeJS.ErrnoException).code === 'ESRCH';
  }
}

// A lock older than staleLockAgeMs or with a dead PID is stale; a vanished lock is not. `lockPath`
// is a parameter for unit tests.
export async function isLockStale(lockPath: string = LOCK_PATH): Promise<boolean> {
  let mtimeMs: number;
  let pidText: string;
  try {
    [{ mtimeMs }, pidText] = await Promise.all([stat(lockPath), readFile(lockPath, 'utf8')]);
  } catch {
    return false;
  }
  if (Date.now() - mtimeMs > staleLockAgeMs) return true;
  const pid = Number.parseInt(pidText, 10);
  return Number.isInteger(pid) && pid > 0 && processIsDead(pid);
}

export async function acquireBuildLock(lockPath: string = LOCK_PATH): Promise<() => Promise<void>> {
  const startedAt = Date.now();
  for (;;) {
    try {
      const handle = await open(lockPath, 'wx');
      await handle.writeFile(String(process.pid));
      await handle.close();
      return () => rm(lockPath, { force: true });
    } catch (err) {
      if ((err as NodeJS.ErrnoException).code !== 'EEXIST') throw err;
      if (Date.now() - startedAt > acquireLockTimeoutMs) {
        throw new Error(
          `timed out after ${acquireLockTimeoutMs}ms waiting for the e2e-real build lock ` +
            `(${lockPath}) — a previous run may have been killed without cleaning it up; ` +
            'delete that file by hand and retry if so.',
        );
      }
      if (await isLockStale(lockPath)) {
        await rm(lockPath, { force: true });
        continue; // retry now: another waiter may win
      }
      await new Promise((r) => setTimeout(r, 200));
    }
  }
}

// Bind a listener to port 0 for a port the OS guarantees free.
export async function getFreePort(): Promise<number> {
  return new Promise((resolvePort, reject) => {
    const probe = createServer();
    probe.once('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const address = probe.address();
      const port = typeof address === 'object' && address ? address.port : 0;
      probe.close(() => resolvePort(port));
    });
  });
}

export async function waitForHealth(url: string, timeoutMs: number): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // Not listening yet: keep polling.
    }
    if (Date.now() > deadline) {
      throw new Error(`server did not answer ${url} within ${timeoutMs}ms`);
    }
    await new Promise((r) => setTimeout(r, 100));
  }
}

export class BoundError extends Error {
  constructor(
    readonly service: string,
    readonly method: string,
    readonly status: number,
    readonly body: string,
  ) {
    super(`${service}.${method} -> ${status}: ${body}`);
  }
}

/** `object: 0` is the Wails Call object, `method: 0` its only method. */
export async function bound<T>(
  baseURL: string,
  bridgePkg: string,
  service: string,
  method: string,
  args?: unknown,
): Promise<T> {
  const res = await fetch(`${baseURL}/wails/runtime`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-wails-window-id': '0' },
    body: JSON.stringify({
      object: 0,
      method: 0,
      args: {
        'call-id': newUuid(),
        methodName: `${bridgePkg}.${service}.${method}`,
        args: args === undefined ? [] : [args],
      },
    }),
  });
  const text = await res.text();
  if (!res.ok) throw new BoundError(service, method, res.status, text);
  if (!text) return undefined as T;
  try {
    return JSON.parse(text) as T;
  } catch {
    // Wails returns a bare string result unquoted.
    return text as T;
  }
}

interface MainWindowApp {
  baseURL: string;
  window: {
    goto(url: string): Promise<unknown>;
    waitForSelector(selector: string): Promise<unknown>;
  };
  call<T>(service: string, method: string, args?: unknown): Promise<T>;
}

/** The prompt router pops up only in its target window; a plain browser page has a random key
 * unless it asks. */
export async function openMainWindow(kira: MainWindowApp): Promise<string> {
  const main = await kira.call<string>('PromptsService', 'MainWindow');
  if (!main) throw new Error('PromptsService.MainWindow returned no window key');
  await kira.window.goto(`${kira.baseURL}/?window=${encodeURIComponent(main)}`);
  await kira.window.waitForSelector('[data-testid="status-bar"]');
  return main;
}
