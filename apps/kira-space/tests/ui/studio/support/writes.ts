import { DATA_OP } from '@shared/protocol/dataOps';
import type { PortSnapshot } from '../../../ipc/support/types';
import type { SeenPortRequest } from './mockStream';

export const mutateSnapshot = (
  connectionId: string,
  path: string,
  ops: unknown[],
  reply: Partial<PortSnapshot> = {},
): PortSnapshot =>
  ({ op: DATA_OP.mutate, payload: { connectionId, path, ops }, ...reply }) as PortSnapshot;

export const invalidateSnapshot = (connectionId: string, path: string): PortSnapshot => ({
  op: DATA_OP.invalidate,
  payload: { connectionId, path },
  response: { kind: 'invalidate' },
});

export const sentMutates = async (stream: {
  ops(): Promise<SeenPortRequest[]>;
}): Promise<SeenPortRequest[]> => (await stream.ops()).filter((o) => o.op === DATA_OP.mutate);

/** The row ops of each mutate sent, in order. */
export const sentOps = async (stream: {
  ops(): Promise<SeenPortRequest[]>;
}): Promise<unknown[][]> =>
  (await sentMutates(stream)).map((o) => (o.payload as { ops: unknown[] }).ops);
