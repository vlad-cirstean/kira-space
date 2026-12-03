import { joinSentences, type MessageKey, t } from '@theme/i18n';
import { copyOrReportError as sharedCopyOrReportError } from '@workbench/behaviour/clipboard';
import { announceApp } from '@workbench/behaviour/liveRegion';
import { errorText } from '@workbench/bridge/codedError';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import type { MenuItem } from '@workbench/state/contextMenu';
import { prettyJson } from '../../beautify';
import { parseIdLabel, toPlainJson, toRelaxedText, toShellText } from '../shared/document/ejson';
import { deleteDocument } from './mutations';
import { useDocumentViewStore } from './state';

// A rejected clipboard write must not vanish: ContextMenu.vue never awaits `onItemClick`, so Copy
// would fail silently (`actionError` exists for this).
function copyOrReportError(tabId: string, text: string, announce: MessageKey): Promise<void> {
  return sharedCopyOrReportError(
    text,
    (message) => useDocumentViewStore().setActionError(tabId, message),
    () => {
      useDocumentViewStore().setActionError(tabId, null);
      announceApp(t(announce));
    },
  );
}

export function confirmDeleteDocument(id: string): Promise<boolean> {
  return useConfirmDialogStore().confirm({
    title: t('studio.documents.deleteConfirm.title'),
    message: joinSentences(
      t('studio.documents.deleteConfirm.body', { id }),
      t('common.confirm.irreversible.body'),
    ),
    confirmLabel: t('common.action.delete.label'),
    tone: 'danger',
  });
}

// "Document" row: Expand all, Collapse all, Copy document, Copy _id, Edit, Delete; shared by the
// row menu and (expand/collapse only) the toolbar.
export function rowMenu(
  tabId: string,
  id: string,
  body: string,
  // A thunk, not a decoded array: decoding every row's `_id` on right-click undid visible-window
  // pruning. Expand all never reads ids.
  allIds: () => string[],
  onEdit: () => void,
  // Edit is shown but disabled with a reason, not omitted (as keyvalue/menu.ts): the row's Edit
  // icon and this entry must agree.
  editGate: { editable: boolean; label: string },
  // Same reasoning as editGate: the row's Delete icon gated only the toolbar button, so this menu
  // could fire a write the row refuses.
  deleteGate: { deletable: boolean; label: string },
): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'expand-all',
      label: t('common.action.expandAll.label'),
      run: () => useDocumentViewStore().setAllExpanded(tabId, [], true),
    },
    {
      type: 'item',
      id: 'collapse-all',
      label: t('common.action.collapseAll.label'),
      run: () => useDocumentViewStore().setAllExpanded(tabId, allIds(), false),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'toggle-expanded',
      label: t('studio.documents.menu.toggleExpanded.label'),
      run: () => useDocumentViewStore().toggleExpanded(tabId, id),
    },
    { type: 'separator' },
    {
      // One named-format submenu, as the SQL grid's `Copy row(s)`: users must tell mongosh syntax
      // from `{"$oid": …}`. Plain JSON first.
      type: 'submenu',
      id: 'copy-document-submenu',
      label: t('studio.copy.document.label'),
      items: [
        {
          type: 'item',
          id: 'copy-plain-json',
          label: t('studio.copy.plainJson.label'),
          run: () => copyOrReportError(tabId, toPlainJson(body), 'studio.copy.plainJson.announce'),
        },
        {
          type: 'item',
          id: 'copy-document',
          label: t('studio.copy.shellMode.label'),
          // The shell form (ObjectId(...), ISODate(...)): what the tree shows and what
          // saveDocumentEdit accepts back.
          run: () => copyOrReportError(tabId, toShellText(body), 'studio.copy.shellMode.announce'),
        },
        {
          type: 'item',
          id: 'copy-as-json',
          label: t('studio.copy.canonicalJson.label'),
          // Canonical extended JSON: already in hand (no re-encode) and accepted by
          // mongoimport/mongosh.
          run: () =>
            copyOrReportError(tabId, prettyJson(body), 'studio.copy.canonicalJson.announce'),
        },
        {
          type: 'item',
          id: 'copy-relaxed-json',
          label: t('studio.copy.relaxedJson.label'),
          run: () =>
            copyOrReportError(tabId, toRelaxedText(body), 'studio.copy.relaxedJson.announce'),
        },
      ],
    },
    {
      type: 'item',
      id: 'copy-id',
      label: t('common.action.copyId.label'),
      // The shell form also makes *Copy _id* a working filter: resolveEjsonWrappers resolves `{
      // _id: ObjectId("...") }` to the same value.
      run: () => copyOrReportError(tabId, parseIdLabel(id).text, 'common.copy.copiedId.announce'),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'edit-document',
      label: editGate.editable ? t('common.action.edit.label') : editGate.label,
      disabled: !editGate.editable,
      run: onEdit,
    },
    {
      type: 'item',
      id: 'delete-document',
      label: deleteGate.deletable ? t('common.action.delete.label') : deleteGate.label,
      danger: true,
      disabled: !deleteGate.deletable,
      // This runs inside contextMenu.ts's `void item.run()`: an unhandled rejection is guaranteed,
      // so catch here.
      run: async () => {
        if (!(await confirmDeleteDocument(id))) return;
        try {
          await deleteDocument(tabId, id);
          useDocumentViewStore().setActionError(tabId, null);
        } catch (err) {
          useDocumentViewStore().setActionError(tabId, errorText(err));
        }
      },
    },
  ];
}
