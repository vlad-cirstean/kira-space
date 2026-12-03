/**
 * The main-thread side of layout. Constructs `layout.worker.ts`, tracks the request sequence and
 * exposes a promise-based `submit`. The worker is stateless per message: `GraphViewState` relays
 * out the whole visible list on every plan change, so no frontier threads between calls
 * (`layoutAppend`'s incremental contract stays covered by `lanes.spec.ts`).
 *
 * **Copy, not transfer, for the request.** `LayoutInput` carries views over the whole
 * `CommitStore`'s parent columns, because the pass must see parents outside the new range.
 * Transferring would detach columns the row renderer reads every frame. `structuredClone` of a
 * typed array clones its whole backing buffer (capacity-doubled, so a 130k-slot view may sit on
 * 256k slots): a memcpy well inside the 400ms page budget. The response is transferred.
 *
 * **Fallback.** A module `Worker` cannot be constructed from a `--extensionDevelopmentPath`
 * webview (cross-origin script throws a synchronous `SecurityError`, which would abort the whole
 * mount from `createLayoutClient`'s default parameter). So `submit` can run `layoutAppend` on the
 * main thread, deferred one macrotask per call. `workerFactory` makes that a one-file change.
 */

import type { LayoutChunk, LayoutInput, LayoutRequest, LayoutResponse } from '@kira/git-core';
import { layoutAppend } from '@kira/git-core';

export interface LayoutClient {
  submit(input: LayoutInput): Promise<LayoutChunk>;
  /** Marks every not-yet-answered `submit()` stale — a refresh, a repo switch or a newer
   *  relayout, whose own result is the one that should land. */
  reset(): void;
  dispose(): void;
}

/** The slice of a real `Worker` this file needs. Production gets a real `Worker` (`createRealWorker`);
 *  a unit test substitutes a fake that never touches a browser worker. */
export interface WorkerLike {
  postMessage(message: unknown): void;
  onmessage: ((event: MessageEvent<LayoutResponse>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
  terminate(): void;
}

/** Vite's documented module-worker form: a literal `new URL(..., import.meta.url)` its static
 *  analysis bundles as a chunk. Keep this exact shape, in its own function apart from the
 *  try/catch that calls it. */
function createRealWorker(): WorkerLike {
  return new Worker(new URL('./layout.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as WorkerLike;
}

/** The fallback above: runs `layoutAppend` on the main thread behind the same `WorkerLike` shape.
 *  `setTimeout` (not a microtask) matches a real worker's response landing after at least one
 *  event-loop turn, and lets the browser paint between calls. */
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
      // Nothing to tear down — no thread, no pending browser-level handle.
    },
  };
  return worker;
}

/** `createLayoutClient`'s actual default: real worker when the webview will allow one,
 *  the main-thread fallback when it throws constructing it. */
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

/** What a `submit()` whose response arrived after an intervening `reset()` rejects with — the
 *  caller's promise settling (rather than hanging forever) is deliberate: a consumer that
 *  raced a repo switch against an in-flight layout request should see that request fail, not
 *  silently never resolve. */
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
  /** Any request whose `sequence` is strictly less than this was issued before the most recent
   *  `reset()` — its eventual response, however it turns out, must not be applied. */
  let staleBelow = 0;
  let disposed = false;
  /** True once any worker answered: a later `onerror` is then a per-request failure, not a
   *  worker that never loaded. */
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
    if (!request) return; // no longer tracked — a duplicate delivery, which never happens, or
    // a response for a sequence this client never submitted; either way, nothing to settle.
    pending.delete(response.sequence);
    if (response.sequence < staleBelow) {
      request.reject(new LayoutClientStaleError(response.sequence));
      return;
    }
    request.resolve(response.chunk);
  }

  function onError(event: ErrorEvent): void {
    // A module worker whose script fails to load (CSP `worker-src`, a 404 chunk after an update)
    // is dead for good and never answers: move to the main-thread layout and replay what is
    // pending instead of leaving every later `submit()` hanging.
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
        worker.postMessage(request); // no transfer list — see this file's own doc comment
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
