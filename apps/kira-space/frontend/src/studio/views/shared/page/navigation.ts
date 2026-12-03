import type { PageCursor } from '@shared/protocol/dataOps';
import { stopOp } from '../viewOp';

// Shared stop/goNext/goPrev/goFirst/goLast/goToPage/resetTokens for documents, grid and keyvalue; `host` is each
// view's tab accessor pair. stream/state.ts does not use this: its goNext is token-only, with no `pageIndex` and no
// other navigation.

export interface PageNavRuntime {
  opId: string | null;
  nextToken: string | null;
  prevToken: string | null;
  count: { value: number } | null;
}

export function pageOffsetCursor(pageIndex: number, pageSize: number): PageCursor {
  return { mode: 'offset', offset: pageIndex * pageSize };
}

/** A new object each call: callers hand it to a request and may keep it. */
export function firstPageCursor(): PageCursor {
  return { mode: 'offset', offset: 0 };
}

export interface PageNavHost<
  R extends PageNavRuntime,
  S extends { pageIndex: number; pageSize: number },
> {
  tab(id: string): S | undefined;
  // Method syntax keeps the parameter bivariant, so a host patching a wider tab state still fits.
  patch(id: string, patch: Partial<S>): void;
  runtime(id: string): R | undefined;
  ensureRuntime(id: string): R;
  load(id: string, cursor: PageCursor, revertPageIndexOnFailure?: number): Promise<void>;
}

export interface PageNavigation<S> {
  stop(id: string): void;
  goNext(id: string): Promise<void>;
  goPrev(id: string): Promise<void>;
  goFirst(id: string): Promise<void>;
  goLast(id: string): Promise<void>;
  goToPage(id: string, n: number): Promise<void>;
  resetTokens(id: string): void;
  /** A query-state change: drop tokens, apply `change`, go to page 0 and reload it. */
  restart(id: string, change: Partial<S>): Promise<void>;
}

export function createPageNavigation<
  R extends PageNavRuntime,
  S extends { pageIndex: number; pageSize: number },
>(host: PageNavHost<R, S>): PageNavigation<S> {
  function stop(id: string): void {
    stopOp(host.runtime(id));
  }

  // Prefer the token, fall back to offset; `pageIndex` advances by one either way. A second Next before the first
  // read returns would reuse the stale nextToken while `pageIndex` bumped twice. `rt.opId !== null` means a load is
  // in flight: ignore the click so `prevIndex` is the last landed page.
  async function goNext(id: string): Promise<void> {
    const tab = host.tab(id);
    if (!tab) return;
    const rt = host.ensureRuntime(id);
    if (rt.opId !== null) return;
    const prevIndex = tab.pageIndex;
    const nextIndex = prevIndex + 1;
    const cursor: PageCursor = rt.nextToken
      ? { mode: 'after', token: rt.nextToken }
      : pageOffsetCursor(nextIndex, tab.pageSize);
    host.patch(id, { pageIndex: nextIndex } as Partial<S>);
    await host.load(id, cursor, prevIndex);
  }

  // F7: same in-flight guard as goNext, same reason — a stray second click must
  // not stack a second optimistic pageIndex move on top of one whose load hasn't landed yet.
  async function goPrev(id: string): Promise<void> {
    const tab = host.tab(id);
    if (!tab) return;
    const rt = host.ensureRuntime(id);
    if (rt.opId !== null) return;
    const prevIndex = tab.pageIndex;
    const targetIndex = Math.max(0, prevIndex - 1);
    const cursor: PageCursor = rt.prevToken
      ? { mode: 'before', token: rt.prevToken }
      : pageOffsetCursor(targetIndex, tab.pageSize);
    host.patch(id, { pageIndex: targetIndex } as Partial<S>);
    await host.load(id, cursor, prevIndex);
  }

  async function goFirst(id: string): Promise<void> {
    const prevIndex = host.tab(id)?.pageIndex;
    host.patch(id, { pageIndex: 0 } as Partial<S>);
    await host.load(id, firstPageCursor(), prevIndex);
  }

  // Requires a count — the toolbar disables the Last-page button until an exact/estimated count
  // has run.
  async function goLast(id: string): Promise<void> {
    const tab = host.tab(id);
    const rt = host.runtime(id);
    if (!tab || !rt?.count) return;
    const prevIndex = tab.pageIndex;
    const pageCount = Math.max(1, Math.ceil(rt.count.value / tab.pageSize));
    const lastIndex = pageCount - 1;
    host.patch(id, { pageIndex: lastIndex } as Partial<S>);
    await host.load(id, pageOffsetCursor(lastIndex, tab.pageSize), prevIndex);
  }

  async function goToPage(id: string, n: number): Promise<void> {
    const tab = host.tab(id);
    if (!tab) return;
    const prevIndex = tab.pageIndex;
    const index = Math.max(0, n);
    host.patch(id, { pageIndex: index } as Partial<S>);
    await host.load(id, pageOffsetCursor(index, tab.pageSize), prevIndex);
  }

  // A keyset token is only meaningful under the query that produced it — every state-changing
  // control resets paging to page 0 and clears whatever tokens were held.
  function resetTokens(id: string): void {
    const rt = host.ensureRuntime(id);
    rt.nextToken = null;
    rt.prevToken = null;
  }

  async function restart(id: string, change: Partial<S>): Promise<void> {
    const prevIndex = host.tab(id)?.pageIndex;
    resetTokens(id);
    host.patch(id, { ...change, pageIndex: 0 });
    await host.load(id, firstPageCursor(), prevIndex);
  }

  return { stop, goNext, goPrev, goFirst, goLast, goToPage, resetTokens, restart };
}
