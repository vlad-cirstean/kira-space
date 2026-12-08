import type {
  EventKey,
  EventPayload,
  ParamsOf,
  RequestKey,
  ResultOf,
  StreamChunkOf,
  StreamKey,
  StreamParamsOf,
  Transport,
} from '@kira/git-ipc';
import { BridgeClient } from '../bridge/client.ts';

/** `request()` is scripted via `onRequest` (may return a `deferred().promise`); `calls` logs
 * requests; `on`/`emit` are in-memory pub/sub. */
export class FakeTransport implements Transport {
  onRequest: (method: RequestKey, params: unknown) => unknown = () => {
    throw new Error('unscripted request');
  };
  readonly calls: Array<{ method: RequestKey; params: unknown }> = [];
  #handlers = new Map<EventKey, Set<(payload: unknown) => void>>();

  request<K extends RequestKey>(method: K, params: ParamsOf<K>): Promise<ResultOf<K>> {
    this.calls.push({ method, params });
    return Promise.resolve(this.onRequest(method, params) as ResultOf<K>);
  }

  on<K extends EventKey>(method: K, handler: (payload: EventPayload<K>) => void): () => void {
    let set = this.#handlers.get(method);
    if (!set) {
      set = new Set();
      this.#handlers.set(method, set);
    }
    const wrapped = handler as (payload: unknown) => void;
    set.add(wrapped);
    return () => set?.delete(wrapped);
  }

  emit<K extends EventKey>(method: K, payload: EventPayload<K>): void {
    for (const handler of this.#handlers.get(method) ?? []) handler(payload);
  }

  stream<K extends StreamKey>(
    _method: K,
    _params: StreamParamsOf<K>,
    _onChunk: (chunk: StreamChunkOf<K>) => void,
  ): Promise<void> {
    return Promise.reject(new Error('not used by these tests'));
  }

  dispose(): void {}
}

type OnFake<S> = { transport: FakeTransport; state: S };

/** `State` over a `BridgeClient` on a fresh `FakeTransport`; `repoId` goes to `setRepoId` before
 * the caller scripts `onRequest`. */
export function stateOnFake<S>(State: new (bridge: BridgeClient) => S): OnFake<S>;
export function stateOnFake<S extends { setRepoId(repoId: string): void }>(
  State: new (bridge: BridgeClient) => S,
  repoId: string,
): OnFake<S>;
export function stateOnFake(
  State: new (bridge: BridgeClient) => object,
  repoId?: string,
): OnFake<object> {
  const transport = new FakeTransport();
  const state = new State(new BridgeClient(transport));
  if (repoId !== undefined) (state as { setRepoId(repoId: string): void }).setRepoId(repoId);
  return { transport, state };
}
