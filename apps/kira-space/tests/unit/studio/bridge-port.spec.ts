import { describe, expect, test } from 'bun:test';
import * as wire from '@shared/protocol/wire';
import type { FakeSocket } from '@workbench/testing/unit/fakeSocket';
import { getStream } from '@workbench/testing/unit/wailsRuntime';
import * as flatbuffers from 'flatbuffers';
import { encodeFrame, type FrameSpec } from '../../support/encodeFrame';

// port.ts calls Stream('engine') once at module scope, so every test in this file drives the one
// resulting connection through the same fake — matching how the real module uses the runtime,
// rather than one fresh socket per test.
const { ready, request, onPortEvent } = await import('../../../frontend/src/studio/bridge/port');
const socket: FakeSocket = getStream('engine');

async function flush(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
}

interface SentRequest {
  kind: 'req';
  id: number;
  op: string;
  payload: unknown;
}

// port.ts now always JSON.stringifies before calling send (P11 edit 3) — socket.sent holds that
// string, real Stream or this fake alike (fakeSocket.ts's own doc comment on `sent`).
function lastSent(): SentRequest {
  return JSON.parse(socket.sent.at(-1) as string) as SentRequest;
}

function frameBuffer(spec: FrameSpec): ArrayBuffer {
  const { bytes } = encodeFrame(spec);
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

// Flips the "KIF1" file identifier (bytes 4-8 of a finished buffer) so wire.Frame.bufferHasIdentifier
// fails — decodeFrame's one no-fallback throw (P11 D1/D5).
function corruptIdentifier(bytes: Uint8Array): ArrayBuffer {
  const copy = bytes.slice();
  copy.set([0, 0, 0, 0], 4);
  return copy.buffer as ArrayBuffer;
}

function resFrameWithUndecodablePayload(id: number): ArrayBuffer {
  const b = new flatbuffers.Builder(256);
  wire.Frame.startFrame(b);
  wire.Frame.addKind(b, wire.FrameKind.res);
  wire.Frame.addId(b, id);
  wire.Frame.addOk(b, true);
  wire.Frame.addPayloadType(b, wire.Payload.ReadResponse);
  const frameOff = wire.Frame.endFrame(b);
  wire.Frame.finishFrameBuffer(b, frameOff);
  const bytes = b.asUint8Array();
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

describe('apps/kira-space/frontend/src/studio/bridge/port.ts — the Stream transport (P57 D2/D3, P11)', () => {
  test('1. a request issued before the stream opens is not sent until it does', async () => {
    const p = request('ping');
    expect(socket.sent).toHaveLength(0); // CONNECTING: send() would throw on the real socket
    socket.__open();
    await ready;
    await flush();
    expect(socket.sent).toHaveLength(1);
    const sent = lastSent();
    expect(sent.op).toBe('ping');
    socket.__message(
      frameBuffer({
        kind: 'res',
        id: sent.id,
        ok: true,
        payload: { type: 'ping', enginePid: 4321, at: 999 },
      }),
    );
    await expect(p).resolves.toEqual({ pong: true, enginePid: 4321, at: 999 });
  });

  test('2. two concurrent requests resolve independently by id', async () => {
    const p1 = request('a');
    const p2 = request('b');
    await flush();
    const [reqA, reqB] = socket.sent.slice(-2).map((v) => JSON.parse(v as string) as SentRequest);
    // Answered out of order — resolution must key off `id`, not arrival order.
    socket.__message(
      frameBuffer({
        kind: 'res',
        id: reqB.id,
        ok: true,
        payload: { type: 'mutate', affectedRows: 222 },
      }),
    );
    socket.__message(
      frameBuffer({
        kind: 'res',
        id: reqA.id,
        ok: true,
        payload: { type: 'mutate', affectedRows: 111 },
      }),
    );
    await expect(p1).resolves.toEqual({ affectedRows: 111 });
    await expect(p2).resolves.toEqual({ affectedRows: 222 });
  });

  test('3. an error frame rejects with its code', async () => {
    const p = request('boom');
    await flush();
    const sent = lastSent();
    socket.__message(
      frameBuffer({
        kind: 'res',
        id: sent.id,
        ok: false,
        error: { message: 'PG is not connected', code: 'E_DISCONNECTED' },
      }),
    );
    await expect(p).rejects.toMatchObject({
      message: 'PG is not connected',
      code: 'E_DISCONNECTED',
    });
  });

  test('4. a request times out per its own timeoutMs, and timeoutMs: null never does', async () => {
    const p = request('slow', null, { timeoutMs: 10 });
    await expect(p).rejects.toThrow('engine request "slow" timed out');

    const never = request('no-timeout', null, { timeoutMs: null });
    const sentinel = Symbol('still pending');
    const race = await Promise.race([never, new Promise((r) => setTimeout(() => r(sentinel), 50))]);
    expect(race).toBe(sentinel);
    // Answer it so the test doesn't leave a dangling pending entry for later tests.
    await flush();
    const sent = lastSent();
    socket.__message(
      frameBuffer({ kind: 'res', id: sent.id, ok: true, payload: { type: 'empty' } }),
    );
    await never;
  });

  test('5. events fan out to every subscriber on a topic, and unsubscribe works', () => {
    const seenA: unknown[] = [];
    const seenB: unknown[] = [];
    const offA = onPortEvent('connection:state', (p) => seenA.push(p));
    const offB = onPortEvent('connection:state', (p) => seenB.push(p));
    socket.__message(
      frameBuffer({
        kind: 'evt',
        topic: 'connection:state',
        payload: { type: 'mutate', affectedRows: 1 },
      }),
    );
    expect(seenA).toEqual([{ affectedRows: 1 }]);
    expect(seenB).toEqual([{ affectedRows: 1 }]);
    offA();
    socket.__message(
      frameBuffer({
        kind: 'evt',
        topic: 'connection:state',
        payload: { type: 'mutate', affectedRows: 2 },
      }),
    );
    expect(seenA).toEqual([{ affectedRows: 1 }]);
    expect(seenB).toEqual([{ affectedRows: 1 }, { affectedRows: 2 }]);
    offB();
  });

  test('8. a response frame with a corrupt file identifier is dropped, not left hanging forever', async () => {
    const p = request('read', null, { timeoutMs: null });
    await flush();
    const sent = lastSent();
    const good = encodeFrame({
      kind: 'res',
      id: sent.id,
      ok: true,
      payload: { type: 'mutate', affectedRows: 1 },
    });
    expect(() => socket.__message(corruptIdentifier(good.bytes))).not.toThrow();
    socket.__message(
      frameBuffer({
        kind: 'res',
        id: sent.id,
        ok: true,
        payload: { type: 'mutate', affectedRows: 7 },
      }),
    );
    await expect(p).resolves.toEqual({ affectedRows: 7 });
  });

  test('9. an event frame with a corrupt file identifier drops just that event', () => {
    const seen: unknown[] = [];
    const off = onPortEvent('bad-event', (p) => seen.push(p));
    const good = encodeFrame({
      kind: 'evt',
      topic: 'bad-event',
      payload: { type: 'mutate', affectedRows: 1 },
    });
    expect(() => socket.__message(corruptIdentifier(good.bytes))).not.toThrow();
    expect(seen).toEqual([]);
    socket.__message(
      frameBuffer({
        kind: 'evt',
        topic: 'bad-event',
        payload: { type: 'mutate', affectedRows: 2 },
      }),
    );
    expect(seen).toEqual([{ affectedRows: 2 }]);
    off();
  });

  // A data op carries no client-side timeout of its own (test 4's own `timeoutMs: null`) —
  // cancellation is the only escape hatch.
  test('10. a response frame whose own payload fails to decode rejects its pending call, not left hanging', async () => {
    const p = request('read', null, { timeoutMs: null });
    await flush();
    const sent = lastSent();
    socket.__message(resFrameWithUndecodablePayload(sent.id));
    await expect(p).rejects.toThrow(
      'frame: payload decode failed: frame: ReadResponse payload is missing',
    );
  });

  // Terminal: closing the stream is not reversible in this module, so this runs last.
  test('11. close rejects every pending request, and later requests reject immediately', async () => {
    const pending = request('during-close');
    await flush();
    socket.__close();
    await expect(pending).rejects.toThrow('engine stream closed before this request answered');
    await expect(request('after-close')).rejects.toThrow('engine stream is closed');
  });
});
