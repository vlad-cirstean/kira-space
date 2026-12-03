import type { KeyValuePage } from '@shared/protocol/page';
import { t } from '@theme/i18n';
import { copyAndAnnounce } from '@workbench/behaviour/clipboard';
import type { MenuItem } from '@workbench/state/contextMenu';

// Copy always; Download/Edit/Delete per connection caps. Edit gate
// (`editable`/`editUnavailableLabel`) is the caller's. Shown disabled with a reason, not omitted,
// so the limit is visible.
export function rowMenu(opts: {
  field: string;
  value: string;
  redisType: KeyValuePage['redisType'];
  canUpdate: boolean;
  canDelete: boolean;
  canDownload: boolean;
  editable: boolean;
  editUnavailableLabel: string;
  onEdit: () => void;
  onDelete: () => void;
  onDownload: () => void;
}): MenuItem[] {
  const isObject = opts.redisType === 'object';
  const items: MenuItem[] = [
    {
      type: 'item',
      id: 'copy-field',
      label: t('studio.keyValue.copyField.label'),
      icon: 'copy',
      run: () => void copyAndAnnounce(opts.field, t('studio.keyValue.copiedField.announce')),
    },
    {
      type: 'item',
      id: 'copy-value',
      label: t('common.action.copyValue.label'),
      icon: 'copy',
      run: () => void copyAndAnnounce(opts.value, t('common.copy.copiedValue.announce')),
    },
  ];

  if (opts.canDownload) {
    items.push({ type: 'separator' });
    items.push({
      type: 'item',
      id: 'download-object',
      label: t('common.action.download.label'),
      icon: 'cloud-download',
      run: opts.onDownload,
    });
  }

  if (!opts.canUpdate && !opts.canDelete) return items;
  items.push({ type: 'separator' });

  if (opts.canUpdate) {
    items.push({
      type: 'item',
      id: 'edit-value',
      label: opts.editable ? t('studio.keyValue.editValue.label') : opts.editUnavailableLabel,
      icon: 'edit',
      disabled: !opts.editable,
      run: opts.onEdit,
    });
  }

  if (opts.canDelete) {
    // DEL/DeleteObject remove the whole item: label says "key"/"object", not "row", so
    // right-clicking one hash field does not read as deleting only it.
    items.push({
      type: 'item',
      id: 'delete-key',
      label: t(isObject ? 'studio.keyValue.deleteObject.label' : 'studio.keyValue.deleteKey.label'),
      icon: 'trash',
      danger: true,
      run: opts.onDelete,
    });
  }

  return items;
}
