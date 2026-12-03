/** Shared `deferred` (settle a fake request from outside) and `sleep` (wait out a real timer). */

export interface Deferred<T> {
  readonly promise: Promise<T>;
  resolve(value: T): void;
  reject(reason?: unknown): void;
}

/** A promise with external `resolve`/`reject`, for async race and ordering tests. */
export function deferred<T = void>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** A real `setTimeout` wait: `ms` 0 lets one macrotask pass; longer lets a debounce or retry timer
 * elapse. */
export function sleep(ms = 0): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
