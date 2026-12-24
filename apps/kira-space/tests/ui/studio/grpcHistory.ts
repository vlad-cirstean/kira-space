import type { ControlSnapshot } from '../../ipc/support/types';
import { IPC } from '../support/ipcChannels';

/** A gRPC tab reads its call history on mount: answers it with none unless the test does. */
export function withGrpcHistory(control: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  return control.some((c) => c.channel === IPC.grpcHistoryList)
    ? [...control]
    : [...control, { channel: IPC.grpcHistoryList, response: [] }];
}
