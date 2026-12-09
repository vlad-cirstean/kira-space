import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { type CollectionChoice, moveToCollectionMenu } from '@workbench/lib/collectionMenu';
import type { MenuItem } from '@workbench/state/contextMenu';
import type { CollectionRowVm } from './state/collections';

// Row and background context menus. Collections are config files, so each action edits one. Actions
// are injected: CollectionsTree.vue performs the menu.
export interface CollectionMenuActions {
  open(row: CollectionRowVm): void;
  newRequest(row: CollectionRowVm): void;
  /** The row/background menu's own "New gRPC request" action. */
  newGrpcRequest(row: CollectionRowVm): void;
  newFolder(row: CollectionRowVm): void;
  newCollection(): void;
  rename(row: CollectionRowVm): void;
  duplicate(row: CollectionRowVm): void;
  /** Confirms, then deletes the rows with their subtrees. */
  remove(rows: readonly CollectionRowVm[]): void;
  /** Every collection, as the Move to collection submenu's choices. */
  collections(): readonly CollectionChoice[];
  moveTo(rows: readonly CollectionRowVm[], collectionId: string): void;
  moveToNewCollection(rows: readonly CollectionRowVm[]): void;
  copyUrl(row: CollectionRowVm): void;
  importPostman(): void;
  /**
   * The background menu's "Import from curl…": paste dialog, always a fresh tab (not row-scoped,
   * unlike importPostman).
   */
  importCurl(): void;
  exportCollection(row: CollectionRowVm): void;
  /** The collection row's "Variables": the Variables tab on its default column. */
  variables(row: CollectionRowVm): void;
  /** The background menu's own "Variables" item. */
  environments(): void;
  /** The background menu's "Dynamic values…": read-only reference dialog, not row-scoped. */
  dynamicValues(): void;
}

// Request and folder rows only: a move lands at a collection's root, a valid target unless every
// row already sits there.
function moveMenu(rows: readonly CollectionRowVm[], actions: CollectionMenuActions): MenuItem {
  const home = rows.every((r) => r.collectionId === rows[0].collectionId)
    ? rows[0].collectionId
    : null;
  return moveToCollectionMenu({
    collections: actions.collections(),
    current: home,
    allowNone: false,
    canMoveTo: (id) => !rows.every((r) => r.collectionId === id && r.parentId === null),
    onMove: (id) => {
      if (id !== null) actions.moveTo(rows, id);
    },
    onNew: () => actions.moveToNewCollection(rows),
  });
}

/**
 * Menu for two or more selected rows. `deleteCount` is the topmost rows a delete removes, matching
 * the confirm prompt.
 */
export function menuForSelection(
  rows: readonly CollectionRowVm[],
  deleteCount: number,
  actions: CollectionMenuActions,
): MenuItem[] {
  const items: MenuItem[] = [];
  if (rows.every((r) => r.kind !== 'collection')) {
    items.push(moveMenu(rows, actions), { type: 'separator' });
  }
  items.push({
    type: 'item',
    id: 'delete',
    label: t('studio.api.collections.deleteMany.label', { count: deleteCount }),
    icon: ICON.delete,
    danger: true,
    shortcut: 'tree.delete',
    run: () => actions.remove(rows),
  });
  return items;
}

function deleteItem(row: CollectionRowVm, actions: CollectionMenuActions): MenuItem {
  return {
    type: 'item',
    id: 'delete',
    label: t('common.action.delete.label'),
    icon: ICON.delete,
    danger: true,
    shortcut: 'tree.delete',
    run: () => actions.remove([row]),
  };
}

export function menuForRow(row: CollectionRowVm, actions: CollectionMenuActions): MenuItem[] {
  if (row.kind === 'request') {
    return [
      {
        type: 'item',
        id: 'open',
        label: t('common.action.open.label'),
        icon: 'go-to-file',
        shortcut: 'tree.open',
        run: () => actions.open(row),
      },
      { type: 'separator' },
      {
        type: 'item',
        id: 'rename',
        label: t('common.action.rename.label'),
        icon: ICON.rename,
        shortcut: 'tree.rename',
        run: () => actions.rename(row),
      },
      {
        type: 'item',
        id: 'duplicate',
        label: t('common.action.duplicate.label'),
        icon: ICON.duplicate,
        shortcut: 'tree.duplicate',
        run: () => actions.duplicate(row),
      },
      {
        type: 'item',
        id: 'copy-url',
        label: t('studio.common.copyUrl.label'),
        icon: 'link',
        disabled: !row.url,
        run: () => actions.copyUrl(row),
      },
      moveMenu([row], actions),
      { type: 'separator' },
      deleteItem(row, actions),
    ];
  }

  const items: MenuItem[] = [
    {
      type: 'item',
      id: 'new-request',
      label: t('studio.api.common.newRequest.label'),
      icon: ICON.add,
      run: () => actions.newRequest(row),
    },
    {
      type: 'item',
      id: 'new-grpc-request',
      label: t('shared.grpc.newRequest.title'),
      icon: 'symbol-interface',
      run: () => actions.newGrpcRequest(row),
    },
    {
      type: 'item',
      id: 'new-folder',
      label: t('studio.api.collections.newFolder.label'),
      icon: 'new-folder',
      run: () => actions.newFolder(row),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'rename',
      label: t('common.action.rename.label'),
      icon: ICON.rename,
      shortcut: 'tree.rename',
      run: () => actions.rename(row),
    },
  ];

  if (row.kind === 'collection') {
    // Variables and Export are collection-level: a collection is the unit of export and owns the
    // default Variables column.
    items.push(
      { type: 'separator' },
      {
        type: 'item',
        id: 'variables',
        label: t('common.module.variables.label'),
        icon: ICON.variables,
        run: () => actions.variables(row),
      },
      {
        type: 'item',
        id: 'export',
        label: t('studio.api.collections.export.label'),
        icon: 'export',
        run: () => actions.exportCollection(row),
      },
    );
  } else {
    items.push(
      {
        type: 'item',
        id: 'duplicate',
        label: t('common.action.duplicate.label'),
        icon: ICON.duplicate,
        shortcut: 'tree.duplicate',
        run: () => actions.duplicate(row),
      },
      moveMenu([row], actions),
    );
  }

  items.push({ type: 'separator' }, deleteItem(row, actions));
  return items;
}

export function backgroundMenu(actions: CollectionMenuActions): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'new-collection',
      label: t('common.newCollection.label'),
      icon: ICON.newCollection,
      run: () => actions.newCollection(),
    },
    {
      type: 'item',
      id: 'import-collection',
      label: t('studio.api.common.importCollection.label'),
      icon: 'cloud-download',
      shortcut: moduleShortcut('api', 'app.import'),
      run: () => actions.importPostman(),
    },
    {
      type: 'item',
      id: 'import-curl',
      label: t('studio.api.common.importCurl.label'),
      icon: 'terminal',
      run: () => actions.importCurl(),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'environments',
      label: t('common.module.variables.label'),
      icon: ICON.variables,
      shortcut: moduleShortcut('api', 'app.environments'),
      run: () => actions.environments(),
    },
    {
      type: 'item',
      id: 'dynamic-values',
      label: t('studio.api.dynamicValues.title'),
      icon: ICON.variables,
      run: () => actions.dynamicValues(),
    },
  ];
}
