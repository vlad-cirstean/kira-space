/** Copy, not transfer, the request: the row renderer still reads the parent columns, which a
 * transfer would detach. A module `Worker` throws `SecurityError` in an extension-development
 * webview, so `submit` can fall back to `layoutAppend` on the main thread. */

import type { LayoutChunk, LayoutInput, LayoutRequest, LayoutResponse } from '@kira/git-core';
import { layoutAppend } from '@kira/git-core';

export interface LayoutClient {
  submit(input: LayoutInput): Promise<LayoutChunk>;
  /** Stale: a refresh, repo switch or newer relayout supersedes the request. */
  reset(): void;
  dispose(): void;
}

/** Production gets a real `Worker`; a unit test substitutes a fake. */
export interface WorkerLike {
  postMessage(message: unknown): void;
  onmessage: ((event: MessageEvent<LayoutResponse>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
  terminate(): void;
}

/** Vite's module-worker form: a literal `new URL(..., import.meta.url)` for static analysis.
 * Keep it apart from the try/catch. */
function createRealWorker(): WorkerLike {
  return new Worker(new URL('./layout.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as WorkerLike;
}

/** `setTimeout`, not a microtask, matches a real worker's async response and lets the browser
 * paint between calls. */
function createMainThreadWorker(): WorkerLike {
  const worker: WorkerLike = {
    onmessage: null,
    onerror: null,
    postMessage(message) {
      const request = message as LayoutRequest;
      setTimeout(() => {
        const { chunk, frontier } = layoutAppend(request.input, request.frontier);
        const response: LayoutResponse = { sequence: request.sequence, chunk, frontier };
        worker.onmessage?.({ data: response } as MessageEvent<LayoutResponse>);
      }, 0);
    },
    terminate() {
      // Nothing to tear down.
    },
  };
  return worker;
}

/** Real worker when the webview allows one, else the main-thread fallback. */
function createWorker(): WorkerLike {
  try {
    return createRealWorker();
  } catch {
    return createMainThreadWorker();
  }
}

interface PendingSubmit {
  readonly request: LayoutRequest;
  readonly resolve: (chunk: LayoutChunk) => void;
  readonly reject: (error: Error) => void;
}

/** A consumer that raced a repo switch against an in-flight request must see it fail, not hang. */
export class LayoutClientStaleError extends Error {
  constructor(sequence: number) {
    super(`layoutClient: request ${sequence}'s response arrived after a reset() — dropped`);
    this.name = 'LayoutClientStaleError';
  }
}

export function createLayoutClient(workerFactory: () => WorkerLike = createWorker): LayoutClient {
  let worker = workerFactory();
  const pending = new Map<number, PendingSubmit>();
  let nextSequence = 0;
  /** A request below this predates the last `reset()`; its response must not be applied. */
  let staleBelow = 0;
  let disposed = false;
  /** Once a worker answered, a later `onerror` is a per-request failure, not a worker that never
   * loaded. */
  let answered = false;
  let usingFallback = false;

  function settleAllPending(error: Error): void {
    for (const [sequence, request] of pending) {
      request.reject(error);
      pending.delete(sequence);
    }
  }

  function attach(target: WorkerLike): void {
    target.onmessage = onMessage;
    target.onerror = onError;
  }

  function onMessage(event: MessageEvent<LayoutResponse>): void {
    answered = true;
    const response = event.data;
    const request = pending.get(response.sequence);
    if (!request) return; // untracked: duplicate or unknown sequence
    pending.delete(response.sequence);
    if (response.sequence < staleBelow) {
      request.reject(new LayoutClientStaleError(response.sequence));
      return;
    }
    request.resolve(response.chunk);
  }

  function onError(event: ErrorEvent): void {
    // A module worker that fails to load (CSP `worker-src`, 404 chunk) never answers: fall back and
    // replay pending, or `submit()` hangs.
    if (!answered && !usingFallback) {
      usingFallback = true;
      worker.onmessage = null;
      worker.onerror = null;
      worker.terminate();
      worker = createMainThreadWorker();
      attach(worker);
      for (const { request } of pending.values()) worker.postMessage(request);
      return;
    }
    settleAllPending(new Error(`layoutClient: worker error — ${event.message}`));
  }

  attach(worker);

  return {
    submit(input: LayoutInput): Promise<LayoutChunk> {
      if (disposed) {
        return Promise.reject(new Error('layoutClient: submit() called after dispose()'));
      }
      const sequence = nextSequence++;
      const request: LayoutRequest = { sequence, input, frontier: undefined };
      return new Promise((resolve, reject) => {
        pending.set(sequence, { request, resolve, reject });
        worker.postMessage(request); // no transfer list; see file doc
      });
    },
    reset(): void {
      staleBelow = nextSequence;
    },
    dispose(): void {
      disposed = true;
      worker.onmessage = null;
      worker.onerror = null;
      settleAllPending(new Error('layoutClient: disposed with a submit() still pending'));
      worker.terminate();
    },
  };
}
