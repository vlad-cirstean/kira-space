import type { UiPage } from '@workbench/testing/ui/driver/api';
import { addMockScript, inMockPage } from '@workbench/testing/ui/driver/ops';
import type { GraphStreamChunkFixture } from './graphStreamFixture';

// Bound GitService methods the transport routes off the stream, by the Wails call name POSTed to
// /wails/runtime.
const BRIDGE_PKG = 'github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge';
const BOUND_GIT_WIRE: Readonly<Record<string, string>> = Object.fromEntries(
  Object.entries({
    AppInit: 'app.init',
    RepoOpen: 'repo.open',
    RepoClose: 'repo.close',
    GraphStatus: 'graph.status',
    GraphLoadMore: 'graph.loadMore',
    GraphRefresh: 'graph.refresh',
    GraphReportFailure: 'graph.reportFailure',
    StatusGet: 'status.get',
    RefsList: 'refs.list',
    CommitDetail: 'commit.detail',
    CommitFileDiff: 'commit.fileDiff',
    WorkingDetail: 'working.detail',
    FileRead: 'file.read',
    FileGoToTarget: 'file.goToTarget',
    BlameLine: 'blame.line',
    SearchRun: 'search.run',
    RepoSettingsGet: 'repoSettings.get',
    RepoSettingsSet: 'repoSettings.set',
    PreflightCheckout: 'preflight.checkout',
    StashList: 'stash.list',
    StashShow: 'stash.show',
    PreflightStashBranch: 'preflight.stashBranch',
    OpRun: 'op.run',
    RemotePullPreflight: 'remote.pullPreflight',
    RemotePushPreflight: 'remote.pushPreflight',
    RemoteRun: 'remote.run',
    RemoteCancel: 'remote.cancel',
    WorktreeList: 'worktree.list',
    PreflightWorktreeAdd: 'preflight.worktreeAdd',
    PreflightWorktreeRemove: 'preflight.worktreeRemove',
    ReviewResolveBase: 'review.resolveBase',
    ReviewFiles: 'review.files',
    ReviewRemovedList: 'review.removed.list',
    ReviewRemovedDismiss: 'review.removed.dismiss',
    ReviewFileDiff: 'review.fileDiff',
    ReviewSnapshot: 'review.snapshot',
    ReviewMark: 'review.mark',
    ReviewMarkMany: 'review.markMany',
    ReviewCommentAdd: 'review.comment.add',
    ReviewCommentList: 'review.comment.list',
    ReviewCommentRemove: 'review.comment.remove',
    ReviewCommentSetState: 'review.comment.setState',
    ReviewCommentReply: 'review.comment.reply',
    ReviewCommentEdit: 'review.comment.edit',
    ReviewCommentClear: 'review.comment.clear',
    ReviewCommentExport: 'review.comment.export',
    CommitResolveChangeRequests: 'commit.resolveChangeRequests',
    BranchResolveChangeRequest: 'branch.resolveChangeRequest',
    BranchChangeRequestIndex: 'branch.changeRequestIndex',
    BranchSyncChangeRequests: 'branch.syncChangeRequests',
    GitHostInfo: 'gitHost.info',
    ChangeRequestBrowserUrl: 'changeRequest.browserUrl',
    ChangeRequestReviewState: 'changeRequest.reviewState',
    ChangeRequestSubmitReview: 'changeRequest.submitReview',
    ChangeRequestComment: 'changeRequest.comment',
    ChangeRequestLineComment: 'changeRequest.lineComment',
  }).map(([name, wire]) => [`${BRIDGE_PKG}.GitService.${name}`, wire]),
);

const GIT_HOST_PROVIDERS_CALL = `${BRIDGE_PKG}.GitHostService.Providers`;

// ResetWindow is no git request: the transport awaits it once per page load before any git call.
const RESET_WINDOW_CALL = `${BRIDGE_PKG}.GitService.ResetWindow`;

interface InstallArgs extends GitStreamMockArgs {
  boundWire: Readonly<Record<string, string>>;
}

function installArgs(args: GitStreamMockArgs): InstallArgs {
  return {
    ...args,
    boundWire: {
      ...BOUND_GIT_WIRE,
      [GIT_HOST_PROVIDERS_CALL]: 'gitHost.providers',
      [RESET_WINDOW_CALL]: 'ResetWindow',
    },
  };
}

// Git requests are bound GitService calls; only graph rows ride the Wails Stream.
// Over addInitScript JSON pass `'repo.open': null`, not `undefined`.
export interface GitStreamMockArgs {
  repoId: string;
  extraResults?: Record<string, unknown>;
  graphStreamChunks?: readonly GraphStreamChunkFixture[];
  /**
   * Per-open chunk lists: open N answers list N, the last repeats. Wins over `graphStreamChunks`.
   */
  graphStreamOpens?: readonly (readonly GraphStreamChunkFixture[])[];
  /** Chunks past this index of the held open are held until `gitStreamRelease`. */
  graphStreamHoldAfter?: number;
  graphStreamHoldOpen?: number;
}

function installInBrowser({
  repoId,
  extraResults,
  graphStreamChunks,
  graphStreamOpens,
  graphStreamHoldAfter,
  graphStreamHoldOpen,
  boundWire,
}: InstallArgs): void {
  const w =
    (window as unknown as { _wails?: { streamFactory?: (name: string) => unknown } })._wails ?? {};
  (window as unknown as { _wails: typeof w })._wails = w;
  const existingFactory = w.streamFactory;

  (window as unknown as { __kiraGitRequests: string[] }).__kiraGitRequests = [];
  const graphFrames: unknown[] = [];
  (window as unknown as { __kiraGitGraphFrames: unknown[] }).__kiraGitGraphFrames = graphFrames;
  const graphSockets: MockSocket[] = [];
  (window as unknown as { __kiraGitGraphDials: () => number }).__kiraGitGraphDials = () =>
    graphSockets.length;
  (window as unknown as { __kiraGitGraphClose: () => void }).__kiraGitGraphClose = () => {
    const socket = graphSockets[graphSockets.length - 1];
    if (!socket) return;
    socket.readyState = CLOSED;
    socket.onclose?.({});
  };
  (window as unknown as { __kiraGitParams: unknown[] }).__kiraGitParams = [];
  (window as unknown as { __kiraGitWindowKeys: string[] }).__kiraGitWindowKeys = [];
  const delivered: number[] = [];
  (window as unknown as { __kiraGitDelivered: number[] }).__kiraGitDelivered = delivered;

  let streamOpenCount = 0;
  const cancelled = new Set<string>();
  const seqCounts: Record<string, number> = {};
  // Server events pushed so far; `__afterCall` may name one.
  const emitted: string[] = [];
  let releaseHeld: (() => void) | undefined;
  (window as unknown as { __kiraGitRelease: () => void }).__kiraGitRelease = () => releaseHeld?.();
  let releaseOne: (() => void) | undefined;
  (window as unknown as { __kiraGitReleaseNext: () => void }).__kiraGitReleaseNext = () =>
    releaseOne?.();
  // Git events reach the page as `kira:git:<event>` Wails events (EmitTo), not stream frames.
  (
    window as unknown as {
      __kiraGitEmit: (method: string, payload: unknown) => Promise<void>;
    }
  ).__kiraGitEmit = (method, payload) => {
    emitted.push(method);
    (
      window as unknown as {
        _wails: { dispatchWailsEvent(e: { name: string; data: unknown }): void };
      }
    )._wails.dispatchWailsEvent({ name: `kira:git:${method}`, data: payload });
    return Promise.resolve();
  };

  const CONNECTING = 0;
  const OPEN = 1;
  const CLOSED = 3;

  interface MockSocket {
    binaryType: string;
    onopen: ((ev: unknown) => void) | null;
    onmessage: ((ev: { data: ArrayBuffer }) => void) | null;
    onclose: ((ev: unknown) => void) | null;
    onerror: ((ev: unknown) => void) | null;
    readyState: number;
    send(data: string): void;
    close(): void;
  }

  // A test's fake clock replaces the global timers; the transport double keeps the real ones.
  const nativeSetTimeout = window.setTimeout.bind(window);

  function deliver(socket: MockSocket, envelope: unknown): Promise<void> {
    const bytes = new TextEncoder().encode(JSON.stringify(envelope));
    return new Promise((resolve) => {
      nativeSetTimeout(() => {
        socket.onmessage?.({ data: bytes.buffer });
        resolve();
      }, 0);
    });
  }

  // Assembled here, not decoded: blobFrame.ts has no encoder because the real client never sends a
  // blob.
  function deliverGraphStreamChunk(
    socket: MockSocket,
    id: string,
    chunk: GraphStreamChunkFixture,
    open: number,
  ): void {
    const blobBytes = Uint8Array.from(atob(chunk.blob), (c) => c.charCodeAt(0));
    const header = {
      t: 'chunk',
      id,
      chunk: {
        repoId: chunk.meta.repoId,
        seq: chunk.meta.seq,
        from: chunk.meta.from,
        to: chunk.meta.to,
        source: chunk.meta.source,
        remaining: chunk.meta.remaining,
        exhausted: chunk.meta.exhausted,
        commits: { $fb: chunk.meta.commitsFb, d: { $blob: true } },
      },
    };
    const headerBytes = new TextEncoder().encode(JSON.stringify(header));
    const out = new Uint8Array(1 + 4 + headerBytes.byteLength + blobBytes.byteLength);
    const view = new DataView(out.buffer);
    out[0] = 0x00;
    view.setUint32(1, headerBytes.byteLength, false);
    out.set(headerBytes, 5);
    out.set(blobBytes, 5 + headerBytes.byteLength);
    nativeSetTimeout(() => {
      delivered[open] = (delivered[open] ?? 0) + 1;
      socket.onmessage?.({ data: out.buffer });
    }, 0);
  }

  function answerRequest(
    method: string | undefined,
    params: unknown,
  ):
    | { failure?: { code: string; message: string }; result?: unknown; delayMs?: number }
    | undefined {
    if (method !== undefined) {
      (window as unknown as { __kiraGitRequests: string[] }).__kiraGitRequests.push(method);
      (window as unknown as { __kiraGitParams: unknown[] }).__kiraGitParams.push({
        method,
        params,
      });
    }
    const resultByMethod: Record<string, unknown> = {
      ResetWindow: null,
      'app.init': {
        serverVersion: 'ui-test',
        dateFormat: '',
        git: { kind: 'ok', path: '/usr/bin/git', version: '2.40.0' },
      },
      'repo.list': { candidates: [], activeRepoId: repoId },
      'refs.list': {
        branches: [
          {
            refname: 'refs/heads/main',
            kind: 'branch',
            shortName: 'main',
            objectId: '0'.repeat(40),
            peeledObjectId: undefined,
            upstream: undefined,
            track: undefined,
            committerDate: 0,
            isHead: true,
            checkedOutIn: undefined,
            annotation: undefined,
          },
        ],
        remoteBranches: [],
        tags: [],
        head: { kind: 'branch', name: 'main' },
      },
      // Repo holds queue their next open behind a close, so an unanswered close would stall it.
      'repo.close': {},
      'graph.refresh': { restarted: false },
      ...extraResults,
    };
    if (method === undefined || !(method in resultByMethod)) return undefined;
    let answer = resultByMethod[method] as
      | { __sequence?: unknown[]; __delayMs?: number }
      | undefined;
    // Holds every reply of this method, so a test can observe the pending state.
    const delayMs = answer && typeof answer === 'object' ? answer.__delayMs : undefined;
    if (answer && typeof answer === 'object' && Array.isArray(answer.__sequence)) {
      const n = seqCounts[method] ?? 0;
      seqCounts[method] = n + 1;
      answer = answer.__sequence[Math.min(n, answer.__sequence.length - 1)] as typeof answer;
    }
    const gate = (
      answer as { __afterCall?: { method: string; before: unknown; after: unknown } } | undefined
    )?.__afterCall;
    if (gate) {
      const seen = (window as unknown as { __kiraGitRequests: string[] }).__kiraGitRequests;
      answer = (
        seen.includes(gate.method) || emitted.includes(gate.method) ? gate.after : gate.before
      ) as typeof answer;
    }
    const failure = (answer as { __error?: { code: string; message: string } } | undefined)
      ?.__error;
    return failure ? { failure, delayMs } : { result: answer, delayMs };
  }

  // A /wails/runtime POST naming a GitService method is answered here; the rest falls through to
  // page.route.
  const nativeFetch = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const href = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    if (
      init?.method === 'POST' &&
      typeof init.body === 'string' &&
      new URL(href, window.location.href).pathname === '/wails/runtime'
    ) {
      const envelope = JSON.parse(init.body) as {
        object?: number;
        method?: number;
        args?: { methodName?: string; args?: unknown[] };
      };
      // The real backend accepts a cancel call (aborted git request); the page.route mock has no
      // entry.
      if (
        envelope.object === 10 &&
        envelope.method === 0 &&
        envelope.args?.methodName === undefined
      ) {
        return new Response('null', {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      const call = envelope.args;
      const wire = call?.methodName === undefined ? undefined : boundWire[call.methodName];
      if (
        wire !== undefined &&
        !(wire === 'gitHost.providers' && !(wire in (extraResults ?? {})))
      ) {
        const arg = (call?.args?.[0] ?? {}) as { windowKey?: string; params?: unknown };
        (window as unknown as { __kiraGitWindowKeys: string[] }).__kiraGitWindowKeys.push(
          arg.windowKey ?? '',
        );
        const outcome = answerRequest(wire, arg.params ?? {});
        if (!outcome) {
          return new Promise<Response>((_, reject) =>
            init.signal?.addEventListener('abort', () =>
              reject(new DOMException('The operation was aborted.', 'AbortError')),
            ),
          );
        }
        await new Promise((resolve) => nativeSetTimeout(resolve, outcome.delayMs ?? 0));
        const json = { 'Content-Type': 'application/json' };
        if (outcome.failure) {
          const body = { code: outcome.failure.code, message: outcome.failure.message };
          return new Response(
            JSON.stringify({ kind: 'RuntimeError', message: JSON.stringify(body), cause: body }),
            { status: 422, headers: json },
          );
        }
        return new Response(JSON.stringify(outcome.result ?? null), { status: 200, headers: json });
      }
    }
    return nativeFetch(input, init);
  };

  function createGitMockSocket(): MockSocket {
    const socket: MockSocket = {
      binaryType: 'arraybuffer',
      onopen: null,
      onmessage: null,
      onclose: null,
      onerror: null,
      readyState: CONNECTING,
      send(data: string) {
        if (socket.readyState === CONNECTING) {
          throw new DOMException('Still in CONNECTING state.', 'InvalidStateError');
        }
        if (socket.readyState === CLOSED) return;
        let frame: { t?: string; id?: string; params?: unknown };
        try {
          frame = JSON.parse(data);
        } catch {
          return;
        }
        graphFrames.push(frame);
        if (frame.id === undefined) return;
        const id = frame.id;
        if (frame.t === 'cancel') {
          cancelled.add(id);
          return;
        }
        // Only `open` is answered, with supplied chunks; `credit` frames are logged only.
        const openChunks = graphStreamOpens
          ? graphStreamOpens[Math.min(streamOpenCount, graphStreamOpens.length - 1)]
          : graphStreamChunks;
        if (frame.t !== 'open' || !openChunks) return;
        const open = streamOpenCount;
        const hold = open === (graphStreamHoldOpen ?? 0) ? graphStreamHoldAfter : undefined;
        streamOpenCount++;
        const now = hold === undefined ? openChunks : openChunks.slice(0, hold);
        for (const chunk of now) deliverGraphStreamChunk(socket, id, chunk, open);
        const held = openChunks.slice(now.length);
        const end = (): void => {
          if (!cancelled.has(id)) deliver(socket, { t: 'end', id });
        };
        const finish = (): void => {
          for (const chunk of held.splice(0)) {
            if (!cancelled.has(id)) deliverGraphStreamChunk(socket, id, chunk, open);
          }
          end();
        };
        releaseOne = (): void => {
          const chunk = held.shift();
          if (chunk && !cancelled.has(id)) deliverGraphStreamChunk(socket, id, chunk, open);
          if (held.length === 0) end();
        };
        if (hold === undefined) finish();
        else releaseHeld = finish;
      },
      close() {
        socket.readyState = CLOSED;
      },
    };
    // Sending before this fires hits a CONNECTING socket, the window bug 2 lived in.
    nativeSetTimeout(() => {
      socket.readyState = OPEN;
      socket.onopen?.({});
    }, 0);
    return socket;
  }

  w.streamFactory = (name: string) => {
    if (name !== 'gitgraph') return existingFactory?.(name);
    const socket = createGitMockSocket();
    graphSockets.push(socket);
    return socket;
  };
}

/** The git stream of a spec that only needs `repo` to open: a file tab or a graph holds it. */
export function openedRepo(repo: { repoId: string; root: string }): GitStreamMockArgs {
  return { repoId: repo.repoId, extraResults: { 'repo.open': repoOpenOk(repo) } };
}

/** A `repo.open` answer as Go sends it; it is never `null`. */
export function repoOpenOk(repo: { repoId: string; root: string }) {
  return {
    kind: 'ok',
    repo: {
      repoId: repo.repoId,
      root: repo.root,
      gitDir: `${repo.root}/.git`,
      commonDir: `${repo.root}/.git`,
      head: { kind: 'branch', name: 'main' },
      isBare: false,
      isLinkedWorktree: false,
    },
  };
}

export async function installGitStreamMock(
  page: UiPage,
  gitRepoId: string,
  extraResults?: Record<string, unknown>,
  graphStreamChunks?: readonly GraphStreamChunkFixture[],
  graphStreamOpens?: readonly (readonly GraphStreamChunkFixture[])[],
  graphStreamHoldAfter?: number,
  graphStreamHoldOpen?: number,
): Promise<void> {
  await inMockPage(
    page,
    installInBrowser,
    installArgs({
      repoId: gitRepoId,
      extraResults,
      graphStreamChunks,
      graphStreamOpens,
      graphStreamHoldAfter,
      graphStreamHoldOpen,
    }),
  );
}

export async function installGitStreamMockOnInit(
  page: UiPage,
  args: GitStreamMockArgs,
): Promise<void> {
  await addMockScript(page, installInBrowser, installArgs(args));
}

/**
 * Every method seen in a `t: 'req'` frame, in order, answered or not. Mirrors `mockStream.ts`'s
 * `ops()`.
 */
export async function gitStreamRequests(page: UiPage): Promise<string[]> {
  return inMockPage(
    page,
    () => (window as unknown as { __kiraGitRequests?: string[] }).__kiraGitRequests ?? [],
  );
}

export async function gitGraphFrames(
  page: UiPage,
): Promise<{ t: string; id?: string; windowKey?: string; credit?: number; params?: unknown }[]> {
  return inMockPage(
    page,
    () => (window as unknown as { __kiraGitGraphFrames?: never[] }).__kiraGitGraphFrames ?? [],
  );
}

export async function gitGraphDials(page: UiPage): Promise<number> {
  return inMockPage(page, () =>
    (window as unknown as { __kiraGitGraphDials: () => number }).__kiraGitGraphDials(),
  );
}

export async function gitGraphClose(page: UiPage): Promise<void> {
  await inMockPage(page, () =>
    (window as unknown as { __kiraGitGraphClose: () => void }).__kiraGitGraphClose(),
  );
}

export async function gitBoundWindowKeys(page: UiPage): Promise<string[]> {
  return inMockPage(
    page,
    () => (window as unknown as { __kiraGitWindowKeys?: string[] }).__kiraGitWindowKeys ?? [],
  );
}

export async function gitStreamParams(page: UiPage, method: string): Promise<unknown[]> {
  return inMockPage(
    page,
    (m) =>
      (
        (window as unknown as { __kiraGitParams?: { method: string; params: unknown }[] })
          .__kiraGitParams ?? []
      )
        .filter((r) => r.method === m)
        .map((r) => r.params),
    method,
  );
}

/**
 * Pushes a server event (`t: 'evt'`) to every open git socket, as the daemon announces
 * `repo.changed`.
 */
export async function gitStreamEmit(page: UiPage, method: string, payload: unknown): Promise<void> {
  await inMockPage(
    page,
    ({ method, payload }) =>
      (
        window as unknown as {
          __kiraGitEmit: (method: string, payload: unknown) => Promise<void>;
        }
      ).__kiraGitEmit(method, payload),
    { method, payload },
  );
}

export async function gitStreamDelivered(page: UiPage, open: number): Promise<number> {
  return inMockPage(
    page,
    (n) => (window as unknown as { __kiraGitDelivered?: number[] }).__kiraGitDelivered?.[n] ?? 0,
    open,
  );
}

export async function gitStreamRelease(page: UiPage): Promise<void> {
  await inMockPage(page, () =>
    (window as unknown as { __kiraGitRelease: () => void }).__kiraGitRelease(),
  );
}

export async function gitStreamReleaseNext(page: UiPage): Promise<void> {
  await inMockPage(page, () =>
    (window as unknown as { __kiraGitReleaseNext: () => void }).__kiraGitReleaseNext(),
  );
}

/** The window key the app sends on its git transport. */
export const pageWindowKey = (page: UiPage): Promise<string> =>
  inMockPage(page, () => new URLSearchParams(location?.search ?? '').get('window') ?? 'main');
