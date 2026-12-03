import { TransportError } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import type { DetailActions } from '../state/detailActions.ts';

/** A rejection is announced instead of dropped, so an unresolved click does not look dead.
 * `transport-closed` means the view is gone. */
export function openFileAnnounced(
  actions: Pick<DetailActions, 'announce'>,
  path: string,
  open: () => Promise<void>,
): void {
  open().catch((err: unknown) => {
    if (err instanceof TransportError && err.code === 'transport-closed') return;
    actions.announce(t('git.fileTree.openError.error', { path, error: errorText(err) }));
  });
}
