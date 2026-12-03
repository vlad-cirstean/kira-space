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
import { shallowRef } from 'vue';

export type ConnectionState = 'connecting' | 'connected' | 'error';

/** The typed client over the `Transport`: `request`/`on`/`stream` forward directly, plus the `app.init` handshake every host needs, turning "a channel exists" into "connectionState is connected" and carrying the git snapshot every `state/` module bootstraps from. Only `connectionState` is a Vue ref; commit data never becomes reactive. */
export class BridgeClient {
  readonly connectionState = shallowRef<ConnectionState>('connecting');

  readonly #transport: Transport;
  #initPromise: Promise<ResultOf<'app.init'>> | undefined;

  constructor(transport: Transport) {
    this.#transport = transport;
  }

  /** Performs the `app.init` handshake once per success however many callers ask; every `state/` module awaits the same promise. A rejection clears the memo before rethrowing so a later call retries, which a webview opened before Kira Studio's socket is up depends on. */
  init(): Promise<ResultOf<'app.init'>> {
    if (!this.#initPromise) {
      this.#initPromise = this.#transport.request('app.init', {}).then(
        (result) => {
          this.connectionState.value = 'connected';
          return result;
        },
        (error: unknown) => {
          this.connectionState.value = 'error';
          this.#initPromise = undefined;
          throw error;
        },
      );
    }
    return this.#initPromise;
  }

  request<K extends RequestKey>(
    method: K,
    params: ParamsOf<K>,
    signal?: AbortSignal,
  ): Promise<ResultOf<K>> {
    return this.#transport.request(method, params, signal);
  }

  on<K extends EventKey>(method: K, handler: (payload: EventPayload<K>) => void): () => void {
    return this.#transport.on(method, handler);
  }

  stream<K extends StreamKey>(
    method: K,
    params: StreamParamsOf<K>,
    onChunk: (chunk: StreamChunkOf<K>) => void,
    signal?: AbortSignal,
  ): Promise<void> {
    return this.#transport.stream(method, params, onChunk, signal);
  }

  dispose(): void {
    this.connectionState.value = 'connecting';
    this.#transport.dispose();
  }
}
