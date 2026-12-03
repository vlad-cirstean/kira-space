/**
 * The main-thread side of layout. Constructs `layout.worker.ts`, tracks the request sequence and
 * exposes a promise-based `submit`. The worker is thin and stateless per message. `GraphViewState`
 * relays out the whole visible list on every plan change, so every request starts a fresh pass with
 * no frontier threaded between calls; `layoutAppend`'s incremental contract stays covered by `lanes.spec.ts`.
 *
 * **The direction of copying is the decision here.** `LayoutInput` carries `parentOffsets`/`parentRows`,
 * views over the *whole* `CommitStore`'s absolute-indexed parent columns, because the pass must see
 * parents outside the new range to patch earlier edges. `submit` gives `postMessage` no transfer list
 * for the request, so structured-clone (copy, not detach) ships: transferring would detach the store's
 * columns, which the row renderer reads every frame. The *response* is transferred, where the size is.
 *
 * - `structuredClone` of a typed array clones its whole backing `ArrayBuffer`, not the view's window.
 *   `CommitStore`'s columns are capacity-doubled, so a 130k-slot `parentRows` view may sit on 256k
 *   slots: a memcpy well inside the 400ms page budget, not a reason to transfer.
 * - The worker's store-side view is stale between pages, which is fine: `layoutAppend`'s input
 *   carries everything the pass reads.
 *
 * **The fallback.** A module `Worker` cannot be constructed from a `--extensionDevelopmentPath`
 * webview: its script lives on `vscode-resource.vscode-cdn.net`, a different origin than the
 * `vscode-webview://` document, and `new Worker()` across origins throws a synchronous `SecurityError`.
 * Uncaught, that throw sits inside `createLayoutClient`'s default parameter, inside `GraphViewModel`'s
 * constructor, inside `setup()`, and aborts the whole app's mount. So `submit` can run `layoutAppend` on
 * the main thread, deferred one macrotask per call so it never blocks the requesting turn.
 * `createLayoutClient`'s `workerFactory` parameter makes that a one-file change; consumers are written
 * against a promise either way.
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

/** Vite's own documented module-worker form: a literal `new URL(..., import.meta.url)`
 *  expression its static analysis recognizes and bundles as its own chunk. Kept in its own
 *  function, separate from the try/catch that calls it (`createWorker`, below) — the literal
 *  form has to stay exactly this shape for Vite to find it, so it may not be built up from a
 *  variable or wrapped in another call. */
function createRealWorker(): WorkerLike {
  return new Worker(new URL('./layout.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as WorkerLike;
}

/** The documented fallback above: runs `layoutAppend` on the main thread behind the same
 *  `WorkerLike` message-passing shape `layoutClient.ts` already drives everything through, so
 *  nothing above this file needs to know which one it got. `setTimeout` (not a microtask) is the
 *  deferral — matching a real worker's response, which always lands after at least one
 *  event-loop turn, and giving the browser a chance to paint a frame in between calls (this is
 *  what "never holds a frame" means for a fallback with no separate thread to hold it). */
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
