import type { ColumnDescriptor, PagePosition } from '@shared/protocol/page';

/** `response` is both the backend half's assertion target and the frontend half's canned answer, via one shared fixture module. */
export interface ControlSnapshot<T = unknown> {
  /** A value from tests/ui/support/ipcChannels.ts's IPC map. */
  channel: string;
  /** Exactly what the renderer sends, to pick among a channel's snapshots; a single snapshot answers any args.
   *  Optional: `JSON.stringify` drops an `undefined` key. */
  args?: unknown;
  /** Optional for the same reason: a `void` channel captures `response: undefined`, dropped by `JSON.stringify`. */
  response?: T;
  /** tests/ui/-only: `mockRuntime.ts` answers this snapshot as a failed bound call (a business-rule rejection, read via `.cause.code`/`.message`);
   *  exclusive with `response`; the backend half ignores it. `details` is ipcerr.Error's optional `json.RawMessage`. */
  error?: { code: string; message: string; details?: unknown };
  /** tests/ui/-only: holds the reply until the spec calls `control.release(channel)`. */
  hold?: boolean;
}

/** One bulk-data snapshot; `response` is logical, never the encoded typed-array page (see LogicalPage). */
export interface PortSnapshot {
  /** A value from shared/protocol/dataOps.ts's DATA_OP map. */
  op: string;
  payload: unknown;
  response?: LogicalPortResponse;
  /** tests/ui/-only: a failed bulk-data op, as ControlSnapshot.error; port.ts rejects with its `.message`/`.code`. Exclusive with `response`. */
  error?: { code: string; message: string; details?: string };
  /** Frontend-only: delays the mocked reply so a spec can observe a request in flight. */
  delayMs?: number;
}

export type LogicalPortResponse =
  | { kind: 'read'; page: LogicalPage; source: 'cache' | 'server' }
  | {
      kind: 'count';
      value: number;
      exact: boolean;
      stale: boolean;
      source: 'cache' | 'server';
    }
  | { kind: 'mutate'; affectedRows: number }
  | { kind: 'preview'; statements: string[] }
  | { kind: 'execute'; pages: LogicalPage[]; transaction?: 'idle' | 'open' }
  | { kind: 'invalidate' };

interface LogicalPageBase {
  position: PagePosition;
}

export interface LogicalTabularPage extends LogicalPageBase {
  kind: 'tabular';
  columns: ColumnDescriptor[];
  rows: (string | null)[][];
  truncatedCells: number;
  /** tests/ui/-only: per-column row indices that came back truncated (the logical `TextColumnChunk.truncated`),
   *  index-aligned with `columns`; absent means none. */
  truncatedRows?: number[][];
}

export interface LogicalDocumentPage extends LogicalPageBase {
  kind: 'document';
  ids: (string | null)[];
  bodies: (string | null)[];
}

export interface LogicalKeyValuePage extends LogicalPageBase {
  kind: 'keyvalue';
  redisType: 'string' | 'hash' | 'list' | 'set' | 'zset' | 'stream' | 'object';
  ttlMs: number | null;
  memoryBytes: number | null;
  fields: (string | null)[];
  values: (string | null)[];
}

export interface LogicalStreamPage extends LogicalPageBase {
  kind: 'stream';
  keys: (string | null)[];
  headers: (string | null)[];
  attrs: (string | null)[];
  timestamps: (string | null)[];
  bodies: (string | null)[];
  visibilityTimeoutSeconds: number | null;
}

export type LogicalPage =
  | LogicalTabularPage
  | LogicalDocumentPage
  | LogicalKeyValuePage
  | LogicalStreamPage;
