import type { MutationRowOp } from '../domain/mutations';
import { type SortSpec, sortSpecSchema } from '../domain/queries';
import type { Page } from './page';

// The bulk data channel group: result pages travel over the dedicated `engine` stream, never a
// bound call.
export const DATA_OP = {
  read: 'data:read',
  count: 'data:count',
  invalidate: 'data:invalidate',
  preview: 'data:preview',
  mutate: 'data:mutate',
  execute: 'data:execute',
  /** Streams one S3 object's bytes into a local file; the engine writes the file itself. */
  objectDownload: 'data:objectDownload',
  cacheStats: 'cache:stats',
  cacheClear: 'cache:clear',
} as const;

export const PORT_EVENT = { cacheStats: 'cache:stats' } as const;

export type { SortSpec };
export { sortSpecSchema };

export type PageCursor =
  | { mode: 'offset'; offset: number }
  | { mode: 'after'; token: string }
  | { mode: 'before'; token: string };

export interface ReadRequestWire {
  opId?: string;
  tabId: string | null;
  connectionId: string;
  path: string;
  projection: string[] | null; // null = every column
  filter: string | null; // free-text WHERE fragment (D9)
  sort: SortSpec | null;
  pageSize: 10 | 100 | 1000 | 10000; // D24
  cursor: PageCursor;
}

export interface CountRequestWire {
  opId?: string;
  tabId: string | null;
  connectionId: string;
  path: string;
  filter: string | null;
  refresh?: boolean;
}

export interface InvalidateRequestWire {
  connectionId: string;
  path: string;
  /**
   * 'all' (default) is the explicit Refresh; 'pages' reloads pages only after a mutation, counts
   * marked stale.
   */
  scope?: 'all' | 'pages';
}

export interface ReadResponse {
  page: Page;
  source: 'cache' | 'server';
}

export interface CountResponse {
  value: number;
  exact: boolean;
  at: number;
  stale: boolean;
  source: 'cache' | 'server';
}

export interface PreviewRequestWire {
  connectionId: string;
  path: string;
  ops: MutationRowOp[];
}

export interface PreviewResponse {
  statements: string[];
}

export interface MutateRequestWire {
  opId?: string;
  tabId: string | null;
  connectionId: string;
  path: string;
  ops: MutationRowOp[];
}

export interface MutateResponse {
  affectedRows: number;
}

export interface ExecuteRequestWire {
  opId: string;
  tabId: string | null;
  connectionId: string;
  path: string;
  statements: string[];
}

export interface ExecuteResponse {
  pages: Page[];
  /** Transaction state after the batch; absent when the engine does not report it (MySQL). */
  transaction?: 'idle' | 'open';
}

export interface ObjectDownloadRequestWire {
  opId?: string;
  tabId: string | null;
  connectionId: string;
  path: string;
  destPath: string;
}

export interface ObjectDownloadResponse {
  bytes: number;
}

export interface CacheStats {
  l2Bytes: number;
  l2BudgetBytes: number;
  l2Entries: number;
  l2Hits: number;
  l2Misses: number;
  l3Entries: number;
}
