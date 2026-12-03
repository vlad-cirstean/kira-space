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

/** Typed client over `Transport`: forwards `request`/`on`/`stream` plus the `app.init` handshake
 * carrying the git snapshot; only `connectionState` is reactive. */
export class BridgeClient {
  readonly connectionState = shallowRef<ConnectionState>('connecting');

  readonly #transport: Transport;
  #initPromise: Promise<ResultOf<'app.init'>> | undefined;

  constructor(transport: Transport) {
    this.#transport = transport;
  }

  /** Runs `app.init` once per success; a rejection clears the memo so a later call retries (a
   * webview opened before the socket is up). */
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
