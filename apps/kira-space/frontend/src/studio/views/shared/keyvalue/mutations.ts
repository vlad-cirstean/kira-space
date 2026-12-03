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

// Mutates immediately. Reserved sentinels `_key`/`$value`: `plan.path` alone cannot name the key.
const KEY_SENTINEL = '_key';
const VALUE_SENTINEL = '$value';
// S3 only: ETag of the opened body, so a save refuses a replaced object.
const ETAG_SENTINEL = '$etag';
// S3 only: marks a save confirmed although the ACL could not be read.
const ACL_RESET_SENTINEL = '$aclReset';

// findTab reads through host.ts, covering a real tab or the browse split's preview pane.
const mutate = createImmediateMutator({
  findTab: keyValueHost,
  reload: (viewKey: string) => useKeyValueViewStore(pinia).reload(viewKey),
  isStale: (viewKey: string) => useKeyValueViewStore(pinia).isStale(viewKey),
});

/** False when the user declined an overwrite prompt. */
export async function saveValueEdit(
  viewKey: string,
  keyName: string,
  newValue: string,
  etag?: string,
): Promise<boolean> {
  const key: Record<string, string> = { [KEY_SENTINEL]: keyName };
  if (etag) key[ETAG_SENTINEL] = etag;
  const changes = { [VALUE_SENTINEL]: newValue };
  // An unreadable ACL answers E_CONFLICT; confirming resends with the reset marker.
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
  // Key is gone but reload still runs so no stale rows linger.
  await mutate(viewKey, [{ kind: 'delete', key: { [KEY_SENTINEL]: keyName } }], (host) => {
    // The deleted key's container level lost a member; no-op without a Browse tab.
    browseInvalidate(host.connectionId, pathParent(host.path) ?? '');
  });
}

// String keys only. The new key's name travels via the `insert` op's `_key`/`$value` sentinels; the
// path only resolves the database.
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
  // The new key's container level gained a member.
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
