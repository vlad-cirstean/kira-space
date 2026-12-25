/**
 * The native `Transport` git-ui's `mount()` receives, with the per-repo-workspace cache over it.
 * Dispatches to `hostHandlers.ts` (host concerns Go has no case for) or the bound `GitService`;
 * graph rows ride the `gitgraph` data plane. A transport holds no socket: it leases repo holds and
 * subscriptions.
 */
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
import { callBound, onGitEvent } from './boundGit';
import { streamGraph } from './graphStream';
import { clearPendingTargets, createHostHandlers } from './hostHandlers';
import { type GitRepoHold, holdGitRepo } from './repoHolds';
import { afterReviewWrite, registerCommentsRefresh } from './reviewRepaint';

/** The two `EventKey`s this host answers itself, never emitted by Go. */
const LOCAL_EVENT_KEYS: ReadonlySet<EventKey> = new Set(['review.target', 'ui.action']);

/** Minimal typed pub-sub for those events; one per transport, matching `remote.on`'s scoping. */
function createLocalEmitter(): {
  on<K extends EventKey>(method: K, handler: (payload: EventPayload<K>) => void): () => void;
  /**
   * Returns whether any listener was registered, so a caller can tell "delivered live" from
   * "nothing listening" and stash for a cold mount.
   */
  emit<K extends EventKey>(method: K, payload: EventPayload<K>): boolean;
} {
  const handlersByMethod = new Map<EventKey, Set<(payload: unknown) => void>>();
  return {
    on(method, handler) {
      let handlers = handlersByMethod.get(method);
      if (!handlers) {
        handlers = new Set();
        handlersByMethod.set(method, handlers);
      }
      const asUnknown = handler as (payload: unknown) => void;
      handlers.add(asUnknown);
      return () => {
        handlersByMethod.get(method)?.delete(asUnknown);
      };
    },
    emit(method, payload) {
      const handlers = handlersByMethod.get(method);
      if (!handlers || handlers.size === 0) return false;
      for (const handler of handlers) handler(payload);
      return true;
    },
  };
}

/**
 * Events pushed per repo; payloads name their `repoId`. `repoSettings.changed` is not scoped to a
 * held repo, so it passes unfiltered.
 */
const REPO_SCOPED_EVENTS: ReadonlySet<EventKey> = new Set([
  'repo.changed',
  'autoFetch.changed',
  'remote.progress',
]);

/**
 * Requests go through the window's shared Go connection (`bridge.GitWindows`); `graph.stream` rides
 * the data plane. The transport tracks opened repos so dispose releases their holds.
 */
function createNativeGitTransport(codeRepoId: string): Transport {
  const inflight = new Set<() => void>();
  const eventOffs = new Set<() => void>();
  const heldRepoIds = new Set<string>();
  let unregisterRefresh = () => {};
  // Only the graph tab sent `repo.open`: a reloaded Review pane or diff tab would otherwise compare
  // against a connection holding no repo.
  const opened = new Map<string, Promise<unknown>>();
  // One window-level hold per opened path (repoHolds.ts).
  const holds = new Map<string, GitRepoHold>();
  const pathByRepoId = new Map<string, string>();
  const send = (method: RequestKey, params: unknown, signal?: AbortSignal): Promise<unknown> =>
    callBound(method, params, signal, inflight);
  const openHold = async (path: string): Promise<unknown> => {
    let hold = holds.get(path);
    if (!hold) {
      hold = holdGitRepo(path);
      holds.set(path, hold);
    }
    try {
      const result = await hold.ready;
      // A test double may answer null.
      const opened = result as ResultOf<'repo.open'> | null;
      const repoId = opened?.kind === 'ok' ? opened.repo.repoId : undefined;
      if (repoId) {
        heldRepoIds.add(repoId);
        pathByRepoId.set(repoId, path);
      } else if (opened && holds.get(path) === hold) {
        // No repository there: the next open asks again.
        holds.delete(path);
        hold.release();
      }
      return result;
    } catch (err) {
      if (holds.get(path) === hold) holds.delete(path);
      hold.release();
      throw err;
    }
  };
  const releaseHolds = () => {
    for (const hold of holds.values()) hold.release();
    holds.clear();
    pathByRepoId.clear();
  };
  const ensureOpen = (params: unknown): Promise<unknown> | undefined => {
    const id = (params as { repoId?: unknown } | undefined)?.repoId;
    if (typeof id !== 'string' || id === '') return undefined;
    let held = opened.get(id);
    if (!held) {
      held = openHold(id).then(
        (result) => {
          heldRepoIds.add(id);
          return result;
        },
        (err: unknown) => {
          opened.delete(id);
          throw err;
        },
      );
      opened.set(id, held);
    }
    return held;
  };
  const remote = {
    async request(method: RequestKey, params: unknown, signal?: AbortSignal): Promise<unknown> {
      if (method === 'repo.close') {
        const id = (params as { repoId: string }).repoId;
        opened.delete(id);
        heldRepoIds.delete(id);
        const path = pathByRepoId.get(id) ?? id;
        holds.get(path)?.release();
        holds.delete(path);
        pathByRepoId.delete(id);
        return {};
      }
      if (method === 'repo.open') return openHold((params as { path: string }).path);
      await ensureOpen(params);
      return send(method, params, signal);
    },
    async stream(
      params: unknown,
      onChunk: (chunk: never) => void,
      signal?: AbortSignal,
    ): Promise<void> {
      await ensureOpen(params);
      return streamGraph(params as never, onChunk as never, signal);
    },
    on(method: EventKey, handler: (payload: never) => void): () => void {
      const scoped = REPO_SCOPED_EVENTS.has(method);
      const off = onGitEvent(method, (payload) => {
        if (scoped && !heldRepoIds.has((payload as { repoId: string }).repoId)) return;
        (handler as (payload: unknown) => void)(payload);
      });
      eventOffs.add(off);
      return () => {
        eventOffs.delete(off);
        off();
      };
    },
    dispose(): void {
      for (const off of eventOffs) off();
      eventOffs.clear();
      for (const cancel of [...inflight]) cancel();
      releaseHolds();
      heldRepoIds.clear();
      unregisterRefresh();
    },
  };
  const local = createLocalEmitter();

  unregisterRefresh = registerCommentsRefresh(
    () => local.emit('ui.action', { action: 'refreshReviewComments' }),
    (repoId) => heldRepoIds.has(repoId),
  );

  const host = createHostHandlers({
    remoteRequest: remote.request as Transport['request'],
    codeRepoId,
    emitLocal: local.emit,
  });

  const transport: Transport = {
    request<K extends RequestKey>(
      method: K,
      params: ParamsOf<K>,
      signal?: AbortSignal,
    ): Promise<ResultOf<K>> {
      const handler = host[method];
      const result = handler
        ? handler(params, signal)
        : (remote.request(method, params, signal) as Promise<ResultOf<K>>);
      // Repaint open review surfaces once a review write succeeds, never on a rejection.
      return result.then((value) => {
        afterReviewWrite(method, params);
        return value;
      });
    },
    // Go-emitted events and the graph stream still forward to remote; only review.target/ui.action
    // are local.
    on<K extends EventKey>(method: K, handler: (payload: EventPayload<K>) => void): () => void {
      return LOCAL_EVENT_KEYS.has(method) ? local.on(method, handler) : remote.on(method, handler);
    },
    stream<K extends StreamKey>(
      _method: K,
      params: StreamParamsOf<K>,
      onChunk: (chunk: StreamChunkOf<K>) => void,
      signal?: AbortSignal,
    ): Promise<void> {
      return remote.stream(params, onChunk, signal);
    },
    dispose(): void {
      remote.dispose();
    },
  };

  return transport;
}

/**
 * Aborts when either signal does; not `AbortSignal.any`. `onAbort` removes both listeners on first
 * fire, else `b`'s would leak for the whole mount.
 */
function linkAbort(a: AbortSignal, b?: AbortSignal): AbortSignal {
  if (!b) return a;
  const controller = new AbortController();
  if (a.aborted || b.aborted) {
    controller.abort();
    return controller.signal;
  }
  const onAbort = () => {
    a.removeEventListener('abort', onAbort);
    b.removeEventListener('abort', onAbort);
    controller.abort();
  };
  a.addEventListener('abort', onAbort);
  b.addEventListener('abort', onAbort);
  return controller.signal;
}

interface SharedClient {
  readonly transport: Transport;
  readonly leases: Set<Transport>;
}

/**
 * A fresh view onto `shared.transport` per call. `request` is untracked (an orphaned response
 * resolves into a dead closure); `on` and `stream` are tracked, so a departed mount's subscriptions
 * stop. `dispose()` releases this lease only; `disposeGitTransport` closes the socket.
 */
function leaseOf(shared: SharedClient): Transport {
  const unsubs = new Set<() => void>();
  const streams = new AbortController();
  let released = false;
  const lease: Transport = {
    request(method, params, signal) {
      return shared.transport.request(method, params, signal);
    },
    on(method, handler) {
      if (released) return () => {};
      const off = shared.transport.on(method, handler);
      unsubs.add(off);
      return () => {
        unsubs.delete(off);
        off();
      };
    },
    stream(method, params, onChunk, signal) {
      return shared.transport.stream(method, params, onChunk, linkAbort(streams.signal, signal));
    },
    dispose(): void {
      if (released) return;
      released = true;
      for (const off of unsubs) off();
      unsubs.clear();
      streams.abort();
      shared.leases.delete(lease);
    },
  };
  shared.leases.add(lease);
  return lease;
}

const sharedClientsByCodeRepoId = new Map<string, SharedClient>();
function evictSharedClient(codeRepoId: string, shared: SharedClient): void {
  sharedClientsByCodeRepoId.delete(codeRepoId);
  for (const lease of [...shared.leases]) lease.dispose();
  shared.transport.dispose();
}

/**
 * One lease per call over one shared client per repo workspace, so a cold remount reuses the stream
 * and hold; the client is disposed when the workspace closes.
 */
export function gitTransportFor(codeRepoId: string): Transport {
  let shared = sharedClientsByCodeRepoId.get(codeRepoId);
  if (!shared) {
    shared = { transport: createNativeGitTransport(codeRepoId), leases: new Set() };
    sharedClientsByCodeRepoId.set(codeRepoId, shared);
  }
  return leaseOf(shared);
}

/**
 * Called from the workspace close path; no-op if the graph tab never mounted. Disposes every lease
 * first, then the client: one `channel.close()`.
 */
export function disposeGitTransport(codeRepoId: string): void {
  const shared = sharedClientsByCodeRepoId.get(codeRepoId);
  if (!shared) return;
  clearPendingTargets(codeRepoId);
  evictSharedClient(codeRepoId, shared);
}
