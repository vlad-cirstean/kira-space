import type { ColumnDescriptor, PagePosition } from '@shared/protocol/page';

export interface ControlSnapshot<T = unknown> {
  /** A value from tests/ui/support/ipcChannels.ts's IPC map. */
  channel: string;
  /**
   * Exactly what the renderer sends, to pick among a channel's snapshots; a single snapshot answers
   * any args.
   */
  args?: unknown;
  response?: T;
  /**
   * tests/ui/-only: answered as a failed bound call; exclusive with `response`; the backend half
   * ignores it.
   */
  error?: { code: string; message: string; details?: unknown };
  hold?: boolean;
}

export interface PortSnapshot {
  /** A value from shared/protocol/dataOps.ts's DATA_OP map. */
  op: string;
  payload: unknown;
  response?: LogicalPortResponse;
  error?: { code: string; message: string; details?: string };
  delayMs?: number;
  /** The reply waits for the stream handle's `release()`. */
  hold?: boolean;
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
  /** Document, key-value and stream pages: the rows whose body or value was cut. */
  cutRows?: number[];
}

interface LogicalTabularPage extends LogicalPageBase {
  kind: 'tabular';
  columns: ColumnDescriptor[];
  rows: (string | null)[][];
  truncatedCells: number;
  truncatedRows?: number[][];
}

interface LogicalDocumentPage extends LogicalPageBase {
  kind: 'document';
  ids: (string | null)[];
  bodies: (string | null)[];
}

interface LogicalKeyValuePage extends LogicalPageBase {
  kind: 'keyvalue';
  redisType: 'string' | 'hash' | 'list' | 'set' | 'zset' | 'stream' | 'object';
  ttlMs: number | null;
  memoryBytes: number | null;
  fields: (string | null)[];
  values: (string | null)[];
}

interface LogicalStreamPage extends LogicalPageBase {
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
