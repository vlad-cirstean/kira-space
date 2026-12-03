import { newUuid } from '@shared/ids';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { reactive } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { data } from '../../bridge/data';

// grid/documents/keyvalue/stream/console state.ts each declared the same DISCONNECTED_CODES set,
// code/message extraction and a byte-identical stop(). The reaction differs per caller (console's
// disconnected branch sets `status = 'idle'` before unmarkHydrated), so classifyLoadError()
// returns a classification and every caller keeps its own lines.
//
// E_NOT_FOUND is not in this set: several adapters throw it for an ordinary query-time condition on
// a live connection (unknown column in a stale projection/sort, dropped table, bad path segment),
// and treating it as a disconnect unmarked hydration and popped the Reconnect & load gate over a
// table whose connection never dropped. data.ts's/control.ts's "no active adapter" throw is the
// true "connection is gone" signal and carries E_ENGINE_DOWN.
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

/** `control.opsCancel(rt.opId)` when there is one — the body all five `stop()` functions share. */
export function stopOp(rt: { opId: string | null } | undefined): void {
  if (rt?.opId) fireAndForget(control.opsCancel(rt.opId), 'cancelOp');
}

/** The per-tab runtime record every view state module keeps, plus its accessor. `runtime` is
 *  reactive(): Vue wraps a nested plain object in a reactive proxy only when read back through the
 *  parent proxy, so `ensureRuntime` re-reads `runtime[tabId]` rather than return the object it
 *  created: an unwrapped reference would bypass the proxy's `set` trap and notify no dependent
 *  render (e.g. a pager button's `disabled`). Each view keeps its own `defaultRuntime()` (shapes
 *  differ). Registers the tab-close cleanup: `onClose` runs first with the record (undefined if
 *  none), then the record is deleted. */
type HasActionError = { actionError: string | null };
type HasSearchOpen = { searchOpen: boolean };

// setActionError and the search-open toggle reduce to "read/write one field on this tab's runtime".
// The three setters are present only when R carries the field (browse has actionError but no
// searchOpen; console the reverse), so calling the wrong one is a type error, not a no-op.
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

// The op-start preamble — status/opId/error/actionError, after a newUuid() —
// byte-identical across grid/documents/keyvalue/stream's state.ts. Returns the op id it stamped,
// for the caller's own request and its `if (rt.opId !== opId) return` supersession checks.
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

// The failure tail shared by grid/documents/keyvalue/stream state.ts and console/state.ts (via
// `onDisconnected`, the one extra line `rt.status = 'idle'` its disconnected branch needs before
// unmarkHydrated: left at 'running', the Stop button comes back permanently red).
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
    // Set the status here: the ReconnectGate sits behind whatever status was last set, so a tab
    // disconnecting mid-load would keep its loading UI behind the gate instead of the idle/error
    // state a reconnect-then-load cycle leaves. onReconnectAndLoad -> load() -> beginOp() corrected
    // it by luck at a distance; this makes the invariant hold by construction.
    rt.status = 'idle';
    opts?.onDisconnected?.();
    useTabsStore().unmarkHydrated(tabId);
    return;
  }
  rt.status = 'error';
  rt.error = { code: failure.code, message: failure.message };
}

// The fields every paged view's `*ViewRuntime` and `defaultRuntime()` share (documents, keyvalue,
// grid, stream state.ts). Each view extends `PagedViewRuntime` with what differs: grid has no
// `rowCount` (it reads the page store), stream no `prevToken` (Kafka/SQS browsing is forward-only);
// neither belongs in the shared base.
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

// The successful-page position block every paged view's `load()` apply opens with. `rowCount` and
// `prevToken` are written only when the runtime record carries the key: grid has no `rowCount`
// (it reads the page store), stream has no `prevToken` (forward-only). Per-view lines stay with
// the caller.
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
  // setFilter nulls `count` before a fresh count runs — a count that then
  // fails used to leave the toolbar blank with no signal it failed or why. Surfaced in the count
  // chip; cleared by the next count that succeeds.
  countError: string | null;
}

/** A count under the old query answers a different question, so a query change clears it. */
export function clearCount(rt: CountRuntime): void {
  rt.count = null;
  rt.countOpId = null;
  rt.countError = null;
}

let countStamp = 0;

// The countOpId-stamp/guard/assign skeleton shared by documents/grid/keyvalue/stream. What
// differs per view (the request's own filter) stays with the caller via `req`; `refresh` (an
// already-stale count re-reads past the L3 hit) is added here.
export async function runTabCount(
  rt: CountRuntime,
  req: { tabId: string; connectionId: string; path: string; filter: string | null },
): Promise<void> {
  const stamp = String(++countStamp);
  rt.countOpId = stamp;
  try {
    const response = await data.count({ ...req, refresh: rt.count?.stale === true });
    // A filter/refresh change since this count started already stamped a newer countOpId (or
    // cleared it) — an answer to the previous request landing now would resurrect a stale total.
    if (rt.countOpId !== stamp) return;
    rt.count = { value: response.value, exact: response.exact, stale: response.stale };
    rt.countError = null;
  } catch (err) {
    // Same supersede guard as the success path, so a stale failure can't overwrite an error (or a
    // clear) that belongs to a newer request.
    if (rt.countOpId !== stamp) return;
    // Leave the previous count (if any) rather than blanking it on a failed refresh.
    rt.countError = classifyLoadError(err).message;
  }
}
