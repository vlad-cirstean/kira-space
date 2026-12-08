import type { ConnectionSummary } from '@shared/domain/connection';
import { AWS_STYLE_KINDS, FILE_KINDS } from '@shared/domain/connection';
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import { decodePath } from '@shared/domain/tree';
import { formatConnectionUri } from '@shared/domain/uri';
import { joinSentences, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { copyAndAnnounce } from '@workbench/behaviour/clipboard';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import type { MenuItem } from '@workbench/state/contextMenu';
import { useTabsStore } from '../../state/tabs';
import { control } from '../bridge/control';
import { useConnectionDialogStore } from '../state/connectionDialogs';
import { useConnectionsStore } from '../state/connections';
import { useConsoleDefaultsStore } from '../state/consoleDefaults';
import { useObjectStoreStore } from '../state/objectStore';
import { schemaDialectFor, useSchemaDialogStore } from '../state/schemas';
import { type CountableKind, countTab, dataQueryCommands } from '../state/viewCommands';
import { nodeIcon } from '../theme/icons';
import { rowKey } from './rowKey';
import { revealConnectionSecret } from './state/connectionReveal';
import { useCredentialsDialogStore } from './state/credentialsDialog';
import { groupParentPath, type TreeRowVm, useFiltersDialogStore, useTreeStore } from './state/tree';

// Shared by the relation, collection, stream and browse row menus: open pair, "Open definition",
// copy-name pair, count row. `row` is the minimal row-like shape.

export interface MenuRowLike {
  connectionId: string;
  path: string;
  name: string;
}

const QUALIFIED_KINDS = new Set([
  'schema',
  'table',
  'view',
  'matview',
  'sequence',
  'function',
  'collection',
]);

// Built locally from the path, never an engine round trip.
function qualifiedNameFor(row: MenuRowLike): string {
  const decoded = decodePath(row.connectionId, row.path);
  return decoded.segments
    .filter((s) => QUALIFIED_KINDS.has(s.kind))
    .map((s) => s.name)
    .join('.');
}

// The Open / Open in new tab pair. The shortcut is display-only: Enter fires the tree's onOpen(row)
// directly.
export function openItems(
  row: MenuRowLike,
  opts: {
    idBase: string;
    label: string;
    icon: string;
    openTab: (connectionId: string, path: string, tabOpts?: { newTab?: boolean }) => unknown;
  },
): MenuItem[] {
  return [
    {
      type: 'item',
      id: opts.idBase,
      label: opts.label,
      icon: opts.icon,
      shortcut: 'tree.open',
      run: () => {
        opts.openTab(row.connectionId, row.path);
      },
    },
    {
      type: 'item',
      id: `${opts.idBase}-new-tab`,
      label: t('common.action.openInNewTab.label'),
      icon: opts.icon,
      run: () => {
        opts.openTab(row.connectionId, row.path, { newTab: true });
      },
    },
  ];
}

// Offered only when the connection's caps say so, never a permanently disabled row.
function definitionItem(row: MenuRowLike): MenuItem[] {
  if (useConnectionsStore().states[row.connectionId]?.caps?.definition !== true) return [];
  return [
    {
      type: 'item',
      id: 'open-definition',
      label: t('studio.project.menu.openDefinition.label'),
      icon: 'file-code',
      run: () => {
        useTabsStore().openDefinitionTab(row.connectionId, row.path);
      },
    },
  ];
}

export function copyNameItems(row: MenuRowLike, qualified = false): MenuItem[] {
  const items: MenuItem[] = [
    {
      type: 'item',
      id: 'copy-name',
      label: t('common.action.copyName.label'),
      icon: 'copy',
      shortcut: 'tree.copyName',
      run: () => void copyAndAnnounce(row.name, t('common.copy.copiedName.announce')),
    },
  ];
  if (qualified) {
    items.push({
      type: 'item',
      id: 'copy-qualified-name',
      label: t('studio.project.menu.copyQualifiedName.label'),
      icon: 'copy',
      run: () =>
        void copyAndAnnounce(
          qualifiedNameFor(row),
          t('studio.project.menu.copyQualifiedName.announce'),
        ),
    });
  }
  return items;
}

// Only relationMenu/collectionMenu share this refreshObject call; other menus' Refresh rows reach
// other store methods.
function refreshItem(row: MenuRowLike): MenuItem {
  return {
    type: 'item',
    id: 'refresh',
    label: t('common.action.refresh.label'),
    icon: 'refresh',
    run: () => useTreeStore().refreshObject(row.connectionId, row.path),
  };
}

// Opens (or reuses) the row's tab and runs Σ on it, so the answer has somewhere to show.
function countItem(
  row: MenuRowLike,
  opts: {
    id: string;
    label: string;
    kind: CountableKind;
    openTab: (connectionId: string, path: string) => { id: string } | null;
  },
): MenuItem {
  return {
    type: 'item',
    id: opts.id,
    label: opts.label,
    icon: 'symbol-numeric',
    run: () => {
      const opened = opts.openTab(row.connectionId, row.path);
      if (opened) countTab(opts.kind, opened.id);
    },
  };
}

// Wraps each item's run so a rejection (clipboard denied, busy DB) lands on the row's error
// popover.
function reportingErrors(row: TreeRowVm, items: MenuItem[]): MenuItem[] {
  const path = row.kind === 'group' ? groupParentPath(row.path) : row.path;
  const guarded = (run: () => void | Promise<void>) => async (): Promise<void> => {
    try {
      await run();
    } catch (err) {
      useTreeStore().reportError(row.connectionId, path, err);
    }
  };
  return items.map((item): MenuItem => {
    if (item.type === 'submenu') return { ...item, items: reportingErrors(row, item.items) };
    if (item.type === 'item' || item.type === 'checkbox')
      return { ...item, run: guarded(item.run) };
    if (item.type === 'radio')
      return {
        ...item,
        items: item.items.map((o) => (o.type === 'option' ? { ...o, run: guarded(o.run) } : o)),
      };
    return item;
  });
}

export function menuForRow(row: TreeRowVm): MenuItem[] {
  return reportingErrors(row, rawMenuForRow(row));
}

function rawMenuForRow(row: TreeRowVm): MenuItem[] {
  switch (row.kind) {
    case 'group':
      return groupMenu(row);
    case 'connection':
      return connectionMenu(row);
    case 'database':
    case 'schema':
      return containerMenu(row);
    case 'table':
    case 'view':
    case 'matview':
      return relationMenu(row);
    case 'collection':
      return collectionMenu(row);
    case 'bucket':
      return bucketMenu(row);
    case 'topic':
    case 'queue':
      return streamNodeMenu(row);
    case 'consumerGroup':
      return consumerGroupMenu(row);
    case 'sequence':
    case 'function':
      return copyNameItems(row, true);
    default:
      return [];
  }
}

// Offered only when the connection's caps say so, as "Open definition"; shared by the three menu
// builders below.
function consoleMenuItem(row: TreeRowVm): MenuItem[] {
  if (useConnectionsStore().states[row.connectionId]?.caps?.sql !== true) return [];
  return [
    {
      type: 'item',
      id: 'open-console',
      label: t('studio.project.menu.openConsole.label'),
      icon: 'terminal',
      run: () => {
        useTabsStore().openConsoleTab(row.connectionId, row.path);
      },
    },
  ];
}

// Network kinds in fields mode only: URI mode keeps its URI encrypted; file and AWS kinds have no
// username/password.
function canUpdateCredentials(record: ConnectionSummary | undefined): boolean {
  return (
    record !== undefined &&
    record.mode === 'fields' &&
    !FILE_KINDS.has(record.kind) &&
    !AWS_STYLE_KINDS.has(record.kind)
  );
}

function connectionMenu(row: TreeRowVm): MenuItem[] {
  const status = useConnectionsStore().states[row.connectionId]?.status ?? 'disconnected';
  const record = useConnectionsStore().connectionRecord(row.connectionId);
  const isLive = status === 'connected' || status === 'connecting';

  const items: MenuItem[] = [
    isLive
      ? {
          type: 'item',
          id: 'disconnect',
          label: t('studio.project.menu.disconnect.label'),
          icon: 'debug-disconnect',
          run: () => useConnectionsStore().disconnectConnection(row.connectionId),
        }
      : {
          type: 'item',
          id: 'connect',
          label: t('common.action.connect.label'),
          icon: 'plug',
          run: () => useConnectionsStore().connectConnection(row.connectionId),
        },
    {
      type: 'item',
      id: 'refresh',
      label: t('common.action.refresh.label'),
      icon: ICON.refresh,
      run: () => useTreeStore().refreshConnection(row.connectionId),
    },
    {
      type: 'item',
      id: 'edit',
      label: t('studio.project.menu.editFile.label'),
      icon: ICON.edit,
      disabled: !record?.file,
      run: () => useConnectionDialogStore().openFile(record?.file ?? ''),
    },
    ...(canUpdateCredentials(record)
      ? [
          {
            type: 'item' as const,
            id: 'update-credentials',
            label: t('studio.project.menu.updateCredentials.label'),
            icon: 'key',
            run: () => useCredentialsDialogStore().openFor(row.connectionId),
          },
        ]
      : []),
    {
      type: 'item',
      id: 'duplicate',
      label: t('common.action.duplicate.label'),
      icon: ICON.duplicate,
      shortcut: 'tree.duplicate',
      run: async () => {
        await useConnectionsStore().duplicateConnection(row.connectionId);
      },
    },
    ...copyNameItems(row),
    {
      type: 'item',
      id: 'copy-uri',
      label: t('studio.project.menu.copyUri.label'),
      icon: 'link',
      shortcut: 'tree.copyUri',
      // Fields mode has no stored URI: one is synthesised, passwordless. A URI-mode URI is
      // ciphertext, so copying it is a gated reveal.
      run: async () => {
        if (!record) return;
        if (record.mode !== 'uri')
          return void copyAndAnnounce(
            formatConnectionUri({ ...record, password: null }),
            t('studio.project.menu.copyUri.announce'),
          );
        const result = await revealConnectionSecret(record.id, record.name, 'uri', () => true);
        if (!result) return;
        if (result.outcome === 'error') throw new Error(result.error);
        if (result.uri === null) throw new Error(t('studio.project.menu.noStoredUri.error'));
        return void copyAndAnnounce(result.uri, t('studio.project.menu.copyUri.announce'));
      },
    },
    {
      type: 'item',
      id: 'filters',
      label: t('studio.project.menu.filters.label'),
      icon: ICON.filter,
      run: () => useFiltersDialogStore().openFiltersDialog(row.connectionId, row.path),
    },
    // SQL-only, the same gate as the console's SQL behaviours.
    ...(schemaDialectFor(record?.kind) !== undefined
      ? [
          {
            type: 'item' as const,
            id: 'schema',
            label: t('studio.project.menu.editSchema.label'),
            icon: 'symbol-structure',
            run: () => useSchemaDialogStore().openSchemaDialog(row.connectionId),
          },
        ]
      : []),
    ...consoleMenuItem(row),
    { type: 'separator' },
    {
      type: 'item',
      id: 'delete',
      label: t('common.action.delete.label'),
      icon: ICON.delete,
      danger: true,
      shortcut: 'tree.delete',
      run: async () => {
        if (
          !(await useConfirmDialogStore().confirm({
            title: t('studio.project.deleteConnectionConfirm.title'),
            message: joinSentences(
              t('studio.project.deleteConnectionConfirm.body', { name: row.name }),
              t('common.confirm.irreversible.body'),
            ),
            confirmLabel: t('common.action.delete.label'),
            tone: 'danger',
          }))
        )
          return;
        await useConnectionsStore().deleteConnection(row.connectionId);
      },
    },
  ];
  return items;
}

// Postgres-only: MariaDB's console already switches database with `USE db;`.
function setAsDefaultMenuItem(row: TreeRowVm): MenuItem[] {
  const record = useConnectionsStore().connectionRecord(row.connectionId);
  if (record?.kind !== 'postgres') return [];
  return [
    {
      type: 'checkbox',
      id: 'set-as-default',
      label: t('studio.project.menu.setDefault.label'),
      icon: 'star',
      checked: useConsoleDefaultsStore().consoleDefaultFor(row.connectionId) === row.path,
      run: () => useConsoleDefaultsStore().setConsoleDefault(row.connectionId, row.path),
    },
  ];
}

// First, ahead of Refresh: the primary action of a redis `database` / s3 `bucket` row
// (caps.keyBrowser). `shortcut: 'tree.open'` is display-only.
function browseMenuItem(row: TreeRowVm): MenuItem[] {
  if (row.kind !== 'database' && row.kind !== 'bucket') return [];
  if (useConnectionsStore().states[row.connectionId]?.caps?.keyBrowser !== true) return [];
  return [
    {
      type: 'item',
      id: 'browse',
      label:
        row.kind === 'bucket'
          ? t('studio.project.menu.browseObjects.label')
          : t('studio.project.menu.browseKeys.label'),
      icon: 'list-tree',
      shortcut: 'tree.open',
      run: () => {
        useTabsStore().openBrowseTab(row.connectionId, row.path);
      },
    },
  ];
}

function containerMenu(row: TreeRowVm): MenuItem[] {
  return [
    ...browseMenuItem(row),
    {
      type: 'item',
      id: 'refresh',
      label: t('common.action.refresh.label'),
      icon: ICON.refresh,
      run: () => useTreeStore().refresh(row.connectionId, row.path),
    },
    ...copyNameItems(row),
    {
      type: 'item',
      id: 'filters',
      label: t('studio.project.menu.filters.label'),
      icon: ICON.filter,
      run: () => useFiltersDialogStore().openFiltersDialog(row.connectionId, row.path),
    },
    ...consoleMenuItem(row),
    ...setAsDefaultMenuItem(row),
  ];
}

// S3 bucket row: containerMenu plus Upload; an empty bucket has no object row to open one from.
// uploadMenuItem lives in state/objectStore.ts.
function bucketMenu(row: TreeRowVm): MenuItem[] {
  return [
    ...containerMenu(row),
    ...useObjectStoreStore().uploadMenuItem(row.connectionId, row.path),
  ];
}

// Own ordering: Open data / Open data in new tab come before Refresh.
function relationMenu(row: TreeRowVm): MenuItem[] {
  return [
    ...openItems(row, {
      idBase: 'open-data',
      label: t('studio.project.menu.openData.label'),
      icon: 'table',
      openTab: (connectionId, path, opts) => useTabsStore().openDataTab(connectionId, path, opts),
    }),
    ...definitionItem(row),
    ...consoleMenuItem(row),
    refreshItem(row),
    ...copyNameItems(row, true),
    countItem(row, {
      id: 'count-rows',
      label: t('studio.project.menu.countRows.label'),
      kind: 'data',
      openTab: (connectionId, path) => useTabsStore().openDataTab(connectionId, path),
    }),
    {
      type: 'submenu',
      id: 'saved-filters',
      label: t('studio.project.menu.savedFilters.label'),
      icon: 'bookmark',
      items: savedFiltersSubmenu(row),
    },
  ];
}

// The collection row: relationMenu opening a 'document' tab, plus "Open definition". No
// saved-filters submenu: saved queries are SQL, with no Mongo-filter analog.
function collectionMenu(row: TreeRowVm): MenuItem[] {
  return [
    ...openItems(row, {
      idBase: 'open-document',
      label: t('common.action.open.label'),
      icon: 'json',
      openTab: (connectionId, path, opts) =>
        useTabsStore().openDocumentTab(connectionId, path, opts),
    }),
    ...definitionItem(row),
    ...consoleMenuItem(row),
    refreshItem(row),
    ...copyNameItems(row, true),
    countItem(row, {
      id: 'count-documents',
      label: t('studio.project.menu.countDocuments.label'),
      kind: 'document',
      openTab: (connectionId, path) => useTabsStore().openDocumentTab(connectionId, path),
    }),
  ];
}

// The synthetic folder has no real node: Refresh reloads the parent listing; Collapse all is here
// to declutter.
function groupMenu(row: TreeRowVm): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'refresh',
      label: t('common.action.refresh.label'),
      icon: ICON.refresh,
      run: () => useTreeStore().refresh(row.connectionId, groupParentPath(row.path)),
    },
    {
      type: 'item',
      id: 'collapse-all',
      label: t('common.action.collapseAll.label'),
      icon: 'collapse-all',
      run: () => useTreeStore().collapseAll(),
    },
  ];
}

// Redis 'namespace'/'key' and s3 'prefix'/'object' rows are not in the tree; their menus are in
// views/browse/menu.ts.

// The topic/queue leaf: open/copy-name only (read-only scope). "Open definition" is gated on
// caps.definition: partitions, config and queue attributes.
function streamNodeMenu(row: TreeRowVm): MenuItem[] {
  return [
    ...openItems(row, {
      idBase: 'open-stream',
      label: t('common.action.open.label'),
      icon: nodeIcon(row.kind),
      openTab: (connectionId, path, opts) => useTabsStore().openStreamTab(connectionId, path, opts),
    }),
    ...definitionItem(row),
    ...copyNameItems(row),
  ];
}

// Apart from the sequence/function case: their caps.definition is true but the adapter throws
// E_UNSUPPORTED, so gating on caps would offer an always-erroring row.
function consumerGroupMenu(row: TreeRowVm): MenuItem[] {
  return [...definitionItem(row), ...copyNameItems(row, true)];
}

// Reads the on-demand cache state/tree.ts fills just before the menu opens, keeping menuForRow()
// synchronous.
function savedFiltersSubmenu(row: TreeRowVm): MenuItem[] {
  const saved = useTreeStore().savedQueries[rowKey(row.connectionId, row.path)] ?? [];
  if (saved.length === 0) {
    return [
      {
        type: 'item',
        id: 'saved-filters-empty',
        label: t('studio.project.menu.savedFilters.empty'),
        disabled: true,
        run: () => {},
      },
    ];
  }
  return saved.map((entry) => ({
    type: 'item' as const,
    id: `saved-filter-${entry.id}`,
    label: entry.name,
    run: async () => {
      const opened = useTabsStore().openDataTab(row.connectionId, row.path);
      if (!opened) return;
      const tabId = opened.id;
      await dataQueryCommands().setFilter(tabId, entry.body.where);
      await dataQueryCommands().setSort(tabId, entry.body.orderBy);
      await control.queriesTouch(entry.id);
    },
  }));
}

export function emptyBackgroundMenu(): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'new-connection',
      label: t('studio.project.connectionDialog.newConnection.title'),
      icon: ICON.add,
      shortcut: moduleShortcut('studio', 'app.new'),
      run: () => useConnectionDialogStore().openNew(),
    },
    {
      type: 'item',
      id: 'refresh-all',
      label: t('common.refreshAll.label'),
      icon: ICON.refresh,
      run: () => useTreeStore().refreshAllConnections(),
    },
    {
      type: 'item',
      id: 'collapse-all',
      label: t('common.action.collapseAll.label'),
      icon: 'collapse-all',
      run: () => useTreeStore().collapseAll(),
    },
  ];
}
