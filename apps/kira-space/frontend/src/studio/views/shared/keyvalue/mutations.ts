import { decodePath, encodePath, pathParent } from '@shared/domain/tree';
import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { pinia } from '../../../../state/pinia';
import { useTabsStore } from '../../../../state/tabs';
import { data } from '../../../bridge/data';
import { isConflictWith } from '../../../state/confirmOverwrite';
import { browseInvalidate } from '../../../state/viewCommands';
import { createImmediateMutator } from '../immediateMutation';
import { keyValueHost } from './host';
import { useKeyValueViewStore } from './state';

// Mutates immediately: no staged plan, no preview step. Uses the same reserved sentinels as
// engine/adapters/redis/mutate.ts (`_key`/`$value`); `plan.path` alone cannot name the target key.
const KEY_SENTINEL = '_key';
const VALUE_SENTINEL = '$value';
// S3 only: the ETag of the body the editor opened, so a save refuses a replaced object.
const ETAG_SENTINEL = '$etag';
// S3 only: marks a save the user confirmed although the object's ACL could not be read.
const ACL_RESET_SENTINEL = '$aclReset';

// findTab reads through the host seam (host.ts) rather than state/tabs.ts's
// findKeyValueTab directly — createImmediateMutator only needs {connectionId, path}, which
// KeyValueHost already carries for either a real tab or the browse split's preview pane.
const mutate = createImmediateMutator({
  findTab: keyValueHost,
  reload: (viewKey: string) => useKeyValueViewStore(pinia).reload(viewKey),
  isStale: (viewKey: string) => useKeyValueViewStore(pinia).isStale(viewKey),
});

/** False when the user declined an overwrite prompt: nothing was written. */
export async function saveValueEdit(
  viewKey: string,
  keyName: string,
  newValue: string,
  etag?: string,
): Promise<boolean> {
  const key: Record<string, string> = { [KEY_SENTINEL]: keyName };
  if (etag) key[ETAG_SENTINEL] = etag;
  const changes = { [VALUE_SENTINEL]: newValue };
  // Decision 6: an unreadable ACL answers E_CONFLICT; confirming resends with the reset marker.
  return mutate(viewKey, [{ kind: 'update', key, changes }], undefined, {
    ops: [{ kind: 'update', key: { ...key, [ACL_RESET_SENTINEL]: '1' }, changes }],
    confirm: confirmAclReset,
    when: (err) => isConflictWith(err, 'aclUnreadable'),
  });
}

function confirmAclReset(detail: string): Promise<boolean> {
  return useConfirmDialogStore().confirm({
    title: t('studio.keyValue.aclReset.title'),
    message: detail,
    confirmLabel: t('studio.keyValue.aclReset.confirm'),
    tone: 'danger',
  });
}

export async function deleteKey(viewKey: string, keyName: string): Promise<void> {
  // The key is gone, but reload still runs so no stale rows linger; the read surfaces the ordinary "key no longer
  // exists" condition.
  await mutate(viewKey, [{ kind: 'delete', key: { [KEY_SENTINEL]: keyName } }], (host) => {
    // P43 F11/D15: a deleted key's own container level (the level a Browse tab shows) just lost
    // a member — a no-op when no Browse tab is open (browseInvalidate's own contract).
    browseInvalidate(host.connectionId, pathParent(host.path) ?? '');
  });
}

// String-type keys only. No existing key for `plan.path` to point at, so the new key's name travels through the
// `insert` op's `_key`/`$value` sentinels; the path only resolves the database. Opens the new key in its own tab; the
// current view shows an unrelated key.
export async function addKey(
  viewKey: string,
  newKeyName: string,
  initialValue: string,
): Promise<void> {
  const host = keyValueHost(viewKey);
  if (!host?.connectionId) return;
  if (useKeyValueViewStore(pinia).isStale(viewKey)) {
    throw new Error(t('studio.common.connectionLost.error'));
  }
  await data.mutate({
    tabId: viewKey,
    connectionId: host.connectionId,
    path: host.path,
    ops: [
      {
        kind: 'insert',
        values: { [KEY_SENTINEL]: newKeyName, [VALUE_SENTINEL]: initialValue },
      },
    ],
  });
  // P43 F11/D15: the new key's own container level just gained a member.
  browseInvalidate(host.connectionId, pathParent(host.path) ?? '');
  const databaseSegment = decodePath(host.connectionId, host.path).segments.find(
    (s) => s.kind === 'database',
  );
  if (!databaseSegment) return;
  const newPath = encodePath([
    { kind: 'database', name: databaseSegment.name },
    { kind: 'key', name: newKeyName },
  ]);
  useTabsStore().openKeyValueTab(host.connectionId, newPath, { newTab: true });
}
