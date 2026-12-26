import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { DATA_OP, PORT_EVENT } from '@shared/protocol/dataOps';
import {
  createDocumentPageBuilder,
  createKeyValuePageBuilder,
  createStreamPageBuilder,
  createTabularPageBuilder,
  pageByteSize,
  type Page as WirePage,
} from '@shared/protocol/page';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { addMockScript, inMockPage } from '@workbench/testing/ui/driver/web';
import type { LogicalPage, LogicalPortResponse, PortSnapshot } from '../../../ipc/support/types';
import { type EncodedFrame, encodeFrame, type FramePayload } from '../../../support/encodeFrame';

export interface SeenPortRequest {
  op: string;
  payload: unknown;
  opId?: string;
}

/** `PortSnapshot` plus a gate: the reply is held until the renderer sends `opsCancel`. */
export type StudioPortSnapshot = PortSnapshot & { untilCancel?: true };

export async function pushCacheStats(
  page: UiPage,
  stats: {
    l2Bytes: number;
    l2BudgetBytes: number;
    l2Entries: number;
    l2Hits: number;
    l2Misses: number;
    l3Entries: number;
  },
): Promise<void> {
  const { bytes } = encodeFrame({
    kind: 'evt',
    topic: PORT_EVENT.cacheStats,
    payload: { type: 'cacheStats', ...stats },
  });
  const base64 = toBase64(bytes);
  await inMockPage(
    page,
    (b) => (globalThis as unknown as { __kiraPushFrame(b: string): void }).__kiraPushFrame(b),
    base64,
  );
}

export interface MockStreamHandle {
  ops(): Promise<SeenPortRequest[]>;
  /** Sends every reply a `hold` snapshot is keeping back. */
  release(): Promise<void>;
}

interface EncodedFrameJSON {
  base64: string;
  idOffset: number;
}

interface PreparedPortSnapshot {
  op: string;
  payload: unknown;
  /**
   * Always a `res` frame built with `id: 0` and `forceDefaults: true`, so `idOffset` names a real
   * byte position to patch.
   */
  frame: EncodedFrameJSON;
  delayMs?: number;
  hold?: boolean;
  untilCancel?: true;
}

function toBase64(bytes: Uint8Array): string {
  return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');
}

function toJSON({ bytes, idOffset }: EncodedFrame): EncodedFrameJSON {
  return { base64: toBase64(bytes), idOffset };
}

function builtPage(logical: LogicalPage): WirePage {
  if (logical.kind === 'tabular') {
    const builder = createTabularPageBuilder(logical.columns);
    for (const row of logical.rows) builder.appendRow(row);
    const page = builder.finish(logical.position);
    if (logical.truncatedRows) {
      logical.truncatedRows.forEach((rows, i) => {
        if (rows) page.chunks[i].truncated = new Uint32Array(rows);
      });
      page.byteSize = pageByteSize(page);
    }
    return page;
  }
  if (logical.kind === 'document') {
    const builder = createDocumentPageBuilder();
    for (let i = 0; i < logical.ids.length; i++) {
      builder.push(logical.ids[i] ?? '', logical.bodies[i] ?? '');
    }
    return builder.finish(logical.position);
  }
  if (logical.kind === 'keyvalue') {
    const builder = createKeyValuePageBuilder({
      redisType: logical.redisType,
      ttlMs: logical.ttlMs,
      memoryBytes: logical.memoryBytes,
    });
    for (let i = 0; i < logical.fields.length; i++) {
      builder.push(logical.fields[i] ?? '', logical.values[i] ?? '');
    }
    return builder.finish(logical.position);
  }
  const builder = createStreamPageBuilder({
    visibilityTimeoutSeconds: logical.visibilityTimeoutSeconds,
  });
  for (let i = 0; i < logical.keys.length; i++) {
    builder.push({
      key: logical.keys[i],
      headers: logical.headers[i] ?? '',
      attrs: logical.attrs[i] ?? '',
      timestamp: logical.timestamps[i],
      // No `?? ''`: body is `string | null`; a Kafka tombstone is a real null.
      body: logical.bodies[i],
    });
  }
  return builder.finish(logical.position);
}

function buildPage(logical: LogicalPage): WirePage {
  const page = builtPage(logical);
  if (logical.cutRows) {
    const chunk = page.kind === 'keyvalue' ? page.values : 'bodies' in page ? page.bodies : null;
    if (chunk) chunk.truncated = new Uint32Array(logical.cutRows);
  }
  return page;
}

function buildFramePayload(response: LogicalPortResponse): FramePayload {
  if (response.kind === 'read') {
    return { type: 'read', page: buildPage(response.page), source: response.source };
  }
  if (response.kind === 'count') {
    return {
      type: 'count',
      value: response.value,
      exact: response.exact,
      at: Date.now(),
      stale: response.stale,
      source: response.source,
    };
  }
  if (response.kind === 'mutate') return { type: 'mutate', affectedRows: response.affectedRows };
  if (response.kind === 'preview') return { type: 'preview', statements: response.statements };
  if (response.kind === 'execute') {
    return { type: 'execute', pages: response.pages.map(buildPage) };
  }
  return { type: 'empty' };
}

function prepareSnapshot(snap: StudioPortSnapshot): PreparedPortSnapshot {
  const frame = snap.error
    ? encodeFrame({ kind: 'res', id: 0, ok: false, error: snap.error, forceDefaults: true })
    : encodeFrame({
        kind: 'res',
        id: 0,
        ok: true,
        payload: snap.response ? buildFramePayload(snap.response) : { type: 'empty' },
        forceDefaults: true,
      });
  return {
    op: snap.op,
    payload: snap.payload,
    frame: toJSON(frame),
    delayMs: snap.delayMs,
    hold: snap.hold,
    untilCancel: snap.untilCancel,
  };
}

const PING_FRAME = toJSON(
  encodeFrame({
    kind: 'res',
    id: 0,
    ok: true,
    payload: { type: 'ping', enginePid: 1, at: 0 },
    forceDefaults: true,
  }),
);

const MISS_FRAMES: Record<string, EncodedFrameJSON> = Object.fromEntries(
  Object.values(DATA_OP).map((op) => [
    op,
    toJSON(
      encodeFrame({
        kind: 'res',
        id: 0,
        ok: false,
        error: { message: `no fixture snapshot for ${op}`, code: 'E_FIXTURE_MISS' },
        forceDefaults: true,
      }),
    ),
  ]),
);

const BROWSER_SCRIPT = readFileSync(resolve(__dirname, 'mockStreamBrowser.js'), 'utf8')
  .trim()
  .replace(/;$/, '');

/**
 * `bridge/port.ts` calls `Stream('engine')` at module scope: install via `addMockScript`,
 * never `inMockPage`.
 */
export async function installMockStream(
  page: UiPage,
  snapshots: readonly StudioPortSnapshot[],
): Promise<MockStreamHandle> {
  const init = {
    snapshots: snapshots.map(prepareSnapshot),
    ping: PING_FRAME,
    miss: MISS_FRAMES,
  };
  await addMockScript(page, `(${BROWSER_SCRIPT})(${JSON.stringify(init)});`);

  return {
    ops: () =>
      inMockPage(
        page,
        () => (globalThis as unknown as { __kiraStreamSeen: SeenPortRequest[] }).__kiraStreamSeen,
      ),
    release: () =>
      inMockPage(page, () =>
        (globalThis as unknown as { __kiraReleaseHeld(): void }).__kiraReleaseHeld(),
      ),
  };
}

const LARGE_POSITION = (rows: number) => ({
  offset: 0,
  pageSize: rows,
  hasMore: false,
  nextToken: null,
  prevToken: null,
  strategy: 'offset' as const,
});

function filler(seed: number, bytes: number): string {
  const unit = `r${seed}-lorem ipsum dolor sit amet `;
  return unit.repeat(Math.ceil(bytes / unit.length)).slice(0, bytes);
}

export function largeDocumentPage(rows: number, bodyBytes: number): LogicalPage {
  const ids: string[] = [];
  const bodies: string[] = [];
  for (let i = 0; i < rows; i++) {
    const id = i.toString(16).padStart(24, '0');
    const head = `{"_id":{"$oid":"${id}"},"n":${i},"tags":["a","b","c"],"nested":{"k":{"v":1,"w":[1,2,3]},"text":"`;
    const tail = '"}}';
    ids.push(id);
    bodies.push(head + filler(i, Math.max(0, bodyBytes - head.length - tail.length)) + tail);
  }
  return { kind: 'document', ids, bodies, position: LARGE_POSITION(rows) };
}

/**
 * A text tabular page of `rows` x `cols` cells of `cellBytes` each; `truncated` flags every cell as
 * cut.
 */
export function largeTabularPage(
  rows: number,
  cols: number,
  cellBytes: number,
  truncated = false,
): LogicalPage {
  const columns = Array.from({ length: cols }, (_, c) => ({
    name: `c${c}`,
    dataType: 'text',
    typeClass: 'text' as const,
    nullable: true,
    isPrimaryKey: false,
    generated: false,
  }));
  const data = Array.from({ length: rows }, (_, r) =>
    Array.from({ length: cols }, (_, c) => filler(r * cols + c, cellBytes)),
  );
  const all = Array.from({ length: rows }, (_, r) => r);
  return {
    kind: 'tabular',
    columns,
    rows: data,
    position: LARGE_POSITION(rows),
    truncatedCells: truncated ? rows * cols : 0,
    truncatedRows: truncated ? columns.map(() => all) : undefined,
  };
}
