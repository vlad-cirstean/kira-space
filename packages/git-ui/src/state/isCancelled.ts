import { TransportError } from '@kira/git-ipc';

export function isCancelledTransport(error: unknown): boolean {
  return error instanceof TransportError && error.code === 'cancelled';
}
