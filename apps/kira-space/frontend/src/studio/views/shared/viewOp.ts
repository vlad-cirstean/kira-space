import { newUuid } from '@shared/ids';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { reactive } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { data } from '../../bridge/data';

// E_NOT_FOUND is excluded: adapters throw it for ordinary live-connection conditions (stale projection, dropped table),
// and treating it as a disconnect popped the Reconnect & load gate. "No active adapter" carries E_ENGINE_DOWN.
const DISCONNECTED_CODES = new Set(['E_ENGINE_DOWN', 'E_CONNECT']);

export interface LoadFailure {
  kind: 'cancelled' | 'disconnected' | 'error';
  code: string;
  message: string;
}

export function classifyLoadError(err: unknown): LoadFailure {
  const code = (err as { code?: string } | undefined)?.code ?? 'E_QUERY';
  const message = errorText(err);
  if (code === 'E_CANCELLED') return { kind: 'cancelled', code, message };
  if (DISCONNECTED_CODES.has(code)) return { kind: 'disconnected', code, message };
  return { kind: 'error', code, message };
}

export function stopOp(rt: { opId: string | null } | undefined): void {
  if (rt?.opId) fireAndForget(control.opsCancel(rt.opId), 'cancelOp');
}

type HasActionError = { actionError: string | null };
type HasSearchOpen = { searchOpen: boolean };

// `ensureRuntime` re-reads `runtime[tabId]` rather than returning the created object: an unwrapped reference bypasses
// the reactive `set` trap and notifies no render. Setters exist only when R carries the field.
export function createRuntimeStore<R>(
  makeDefault: () => R,
  opts: { onClose?: (tabId: string, rt: R | undefined) => void } = {},
): {
  runtime: Record<string, R>;
  ensureRuntime(tabId: string): R;
} & (R extends HasActionError
  ? { setActionError(tabId: string, message: string | null): void }
  : object) &
  (R extends HasSearchOpen
    ? { toggleSearchOpen(tabId: string): void; setSearchOpen(tabId: string, open: boolean): void }
    : object) {
  const runtime = reactive({} as Record<string, R>);

  function ensureRuntime(tabId: string): R {
    if (!runtime[tabId]) {
      runtime[tabId] = makeDefault();
    }
    return runtime[tabId];
  }

  function setActionError(tabId: string, message: string | null): void {
    const rt = runtime[tabId] as unknown as HasActionError | undefined;
    if (rt) rt.actionError = message;
  }

  function toggleSearchOpen(tabId: string): void {
    const rt = runtime[tabId] as unknown as HasSearchOpen | undefined;
    if (rt) rt.searchOpen = !rt.searchOpen;
  }

  function setSearchOpen(tabId: string, open: boolean): void {
    const rt = runtime[tabId] as unknown as HasSearchOpen | undefined;
    if (rt) rt.searchOpen = open;
  }

  // closeTab cannot import a leaf view module, so the cleanup registers here.
  registerTabRuntimeCleanup((tabId) => {
    opts.onClose?.(tabId, runtime[tabId]);
    delete runtime[tabId];
  });

  return { runtime, ensureRuntime, setActionError, toggleSearchOpen, setSearchOpen } as never;
}

interface OpPreambleRuntime {
  status: string;
  opId: string | null;
  error: { code: string; message: string } | null;
  actionError: string | null;
}

// Op-start preamble byte-identical across grid/documents/keyvalue/stream state.ts. Returns the stamped op id for supersession checks.
export function beginOp(rt: OpPreambleRuntime): string {
  const opId = newUuid();
  rt.status = 'loading';
  rt.opId = opId;
  rt.error = null;
  rt.actionError = null;
  return opId;
}

interface LoadFailureRuntime {
  status: string;
  opId: string | null;
  error: { code: string; message: string } | null;
}

// Failure tail shared by the view state modules; `onDisconnected` sets `rt.status = 'idle'` before unmarkHydrated, else
// the Stop button stays permanently red.
export function applyLoadFailure(
  rt: LoadFailureRuntime,
  opId: string,
  err: unknown,
  tabId: string,
  opts?: { onDisconnected?(): void },
): void {
  if (rt.opId !== opId) return;
  rt.opId = null;
  const failure = classifyLoadError(err);
  if (failure.kind === 'cancelled') {
    rt.status = 'cancelled';
    return;
  }
  if (failure.kind === 'disconnected') {
    // Set here: ReconnectGate shows the last status, so a mid-load disconnect would keep the loading UI behind the gate.
    rt.status = 'idle';
    opts?.onDisconnected?.();
    useTabsStore().unmarkHydrated(tabId);
    return;
  }
  rt.status = 'error';
  rt.error = { code: failure.code, message: failure.message };
}

// grid has no `rowCount` (reads the page store), stream no `prevToken` (forward-only).
export interface PagedViewRuntime {
  status: 'idle' | 'loading' | 'error' | 'cancelled';
  error: { code: string; message: string } | null;
  actionError: string | null;
  opId: string | null;
  count: { value: number; exact: boolean; stale: boolean } | null;
  countOpId: string | null;
  countError: string | null;
  hasMore: boolean;
  nextToken: string | null;
  searchOpen: boolean;
}

export function defaultPagedRuntime(): PagedViewRuntime {
  return {
    status: 'idle',
    error: null,
    actionError: null,
    opId: null,
    count: null,
    countOpId: null,
    countError: null,
    hasMore: false,
    nextToken: null,
    searchOpen: false,
  };
}

interface ApplyPagePositionRuntime {
  status: PagedViewRuntime['status'];
  opId: string | null;
  hasMore: boolean;
  nextToken: string | null;
  rowCount?: number;
  prevToken?: string | null;
}

// `rowCount`/`prevToken` are written only when the runtime record has the key.
export function applyPagePosition(
  rt: ApplyPagePositionRuntime,
  page: {
    rowCount: number;
    position: { hasMore: boolean; nextToken: string | null; prevToken: string | null };
  },
): void {
  rt.status = 'idle';
  rt.opId = null;
  if ('rowCount' in rt) rt.rowCount = page.rowCount;
  rt.hasMore = page.position.hasMore;
  rt.nextToken = page.position.nextToken;
  if ('prevToken' in rt) rt.prevToken = page.position.prevToken;
}

interface CountRuntime {
  count: { value: number; exact: boolean; stale: boolean } | null;
  countOpId: string | null;
  // Set by a failed count, cleared by the next success: setFilter nulls `count`, so a failure would otherwise leave the toolbar blank.
  countError: string | null;
}

/** A count under the old query answers a different question, so a query change clears it. */
export function clearCount(rt: CountRuntime): void {
  rt.count = null;
  rt.countOpId = null;
  rt.countError = null;
}

let countStamp = 0;

// `req` carries the view's own filter; `refresh` re-reads an already-stale count past the L3 hit.
export async function runTabCount(
  rt: CountRuntime,
  req: { tabId: string; connectionId: string; path: string; filter: string | null },
): Promise<void> {
  const stamp = String(++countStamp);
  rt.countOpId = stamp;
  try {
    const response = await data.count({ ...req, refresh: rt.count?.stale === true });
    // A newer count stamped countOpId (or cleared it): landing now would resurrect a stale total.
    if (rt.countOpId !== stamp) return;
    rt.count = { value: response.value, exact: response.exact, stale: response.stale };
    rt.countError = null;
  } catch (err) {
    // Same supersede guard: a stale failure must not overwrite a newer request's error or clear.
    if (rt.countOpId !== stamp) return;
    // Keep the previous count rather than blanking it on a failed refresh.
    rt.countError = classifyLoadError(err).message;
  }
}
