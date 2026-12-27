import { CHANNEL } from '@shared/protocol/events';
import type { UiPage } from '../../fixtures';
import { emitEvent } from '../../support/mockRuntime';

/** The connection returns under a new session, as when another window reconnects it. */
export async function swapSession(
  page: UiPage,
  connectionId: string,
  caps: unknown,
): Promise<void> {
  await emitEvent(page, CHANNEL.connectionState, {
    connectionId,
    status: 'connected',
    serverVersion: null,
    error: null,
    since: 1735689600002,
    caps,
  });
}
