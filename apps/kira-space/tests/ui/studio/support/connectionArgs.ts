import type { ConnectionSummary } from '@shared/domain/connection';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';
import { newConnectionArgs } from './connect';

// The `connections.create` args the dialog sends per engine; colour and connection fields live in
// the file.
export function mongoCreateArgs(name: string) {
  return newConnectionArgs(name, 'mongodb');
}

export function redisCreateArgs(name: string) {
  return newConnectionArgs(name, 'redis');
}

export function postgresCreateArgs(name: string, _color?: string) {
  return newConnectionArgs(name, 'postgres');
}

export function mariadbCreateArgs(name: string) {
  return newConnectionArgs(name, 'mariadb');
}

/** Empty list, then the dialog's `connections.create`: a test that adds one connection. */
export function newConnectionControl(
  args: Record<string, unknown>,
  summary: ConnectionSummary,
): ControlSnapshot[] {
  return [
    { channel: IPC.connectionsList, response: [] },
    { channel: IPC.connectionsCreate, args, response: summary },
  ];
}
