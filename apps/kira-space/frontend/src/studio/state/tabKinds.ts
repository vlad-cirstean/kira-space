import { hasRequestBody, httpRequestTitle } from '@kira/api-core';
import type { PaletteColor } from '@shared/domain/color';
import {
  defaultGrpcRequestTabState,
  type GrpcRequestTabState,
  grpcRequestTabStateSchema,
  grpcRequestTitle,
} from '@shared/domain/grpc';
import {
  defaultHttpRequestTabState,
  type HttpRequestTabState,
  httpRequestTabStateSchema,
} from '@shared/domain/http';
import { tabTitle } from '@shared/domain/tabs';
import { pathTail } from '@shared/domain/tree';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import type { MenuItem } from '@workbench/state/contextMenu';
import { parseStateWith, type TabKindRegistry } from '@workbench/tabs/types';
import { useLayoutStore } from '../../state/layout';
import { useSettingsStore } from '../../state/settings';
import {
  type BrowseTabRecord,
  type BrowseTabState,
  browseTabStateSchema,
  type ConsoleTabRecord,
  type ConsoleTabState,
  consoleTabStateSchema,
  type DataTabRecord,
  type DataTabState,
  type DefinitionTabRecord,
  type DefinitionTabState,
  type DocumentTabRecord,
  type DocumentTabState,
  dataTabStateSchema,
  defaultBrowseTabState,
  defaultConsoleTabState,
  defaultDataTabState,
  defaultDefinitionTabState,
  defaultDocumentTabState,
  defaultKeyValueTabState,
  defaultStreamTabState,
  definitionTabStateSchema,
  documentTabStateSchema,
  type EnvironmentsTabState,
  environmentsTabStateSchema,
  type GrpcRequestTabRecord,
  type HttpRequestTabRecord,
  type KeyValueTabRecord,
  type KeyValueTabState,
  keyValueTabStateSchema,
  STUDIO_TAB_KIND_MODE,
  type StreamTabRecord,
  type StreamTabState,
  type StudioTabKind,
  streamTabStateSchema,
  type TabRecord,
} from '../../state/tabDomain';
import { dropForTab as dropConsoleResultPagesForTab } from '../views/console/resultPages';
import { hasOpenTransaction } from '../views/console/transaction';
import { drop as dropDocumentPagesForTab } from '../views/documents/page';
import { drop as dropGridPagesForTab } from '../views/grid/page';
import { usePendingChangesStore } from '../views/grid/pendingChanges';
import { isEditDirty } from '../views/shared/editDirty';
import { drop as dropKeyValuePagesForTab } from '../views/shared/keyvalue/page';
import { drop as dropStreamPagesForTab } from '../views/stream/page';
import { useConnectionsStore } from './connections';
import { useTabIncognitoStore } from './tabIncognito';

// API close guard and project-tree reveal, injected by state/wiring.ts: their stores read the tabs
// store, which evaluates this registry at load.
interface StudioTabKindDeps {
  isRequestDirty(tabId: string): boolean;
  confirmRequestClose(tabId: string): Promise<boolean>;
  revealInTree(connectionId: string, path: string): Promise<void>;
}
let deps: StudioTabKindDeps | null = null;

export function wireStudioTabKinds(d: StudioTabKindDeps): void {
  deps = d;
}

function studioDeps(): StudioTabKindDeps {
  if (!deps) throw new Error('studio tabKinds: wireStudioTabKinds was never called');
  return deps;
}

// Component-free half of the tab-kind registry, split from workbench/tabViews.ts so state/ avoids a
// workbench edge biome.json forbids.
type TabIcon = string;

const KIND_ICON: Record<string, string> = {
  table: 'table',
  view: 'eye',
  matview: 'symbol-structure',
};

function railColor(tab: TabRecord): PaletteColor | undefined {
  return useConnectionsStore().connectionRecord(tab.connectionId)?.color;
}

// Both request kinds' context-menu entry; `setIncognito`'s listener flushes the tab's row on the
// on-transition.
function incognitoMenuExtras(tab: TabRecord): MenuItem[] {
  const tabIncognitoStore = useTabIncognitoStore();
  return [
    {
      type: 'item',
      id: 'incognito',
      label: tabIncognitoStore.isIncognito(tab.id)
        ? t('studio.tabs.incognitoOff.label')
        : t('studio.tabs.incognito.label'),
      icon: 'eye-closed',
      run: () => tabIncognitoStore.setIncognito(tab.id, !tabIncognitoStore.isIncognito(tab.id)),
    },
  ];
}

// Every Studio kind addresses a tree node, so "Reveal in project panel" fits all seven.
function revealInProjectPanel(tab: TabRecord): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'reveal-in-project-panel',
      label: t('studio.tabs.revealInProject.label'),
      icon: 'target',
      run: () => {
        if (!tab.connectionId) return;
        // A hidden panel has no mounted tree, so reveal would do nothing.
        const layoutStore = useLayoutStore();
        if (!layoutStore.panel.project.visible) layoutStore.toggleProjectPanel();
        void studioDeps().revealInTree(tab.connectionId, tab.path);
      },
    },
  ];
}

function noDrop(): void {
  // definition/browse have no page store to free.
}

// Database and API module kinds, merged into TAB_KINDS.
export const STUDIO_TAB_KINDS: TabKindRegistry<
  StudioTabKind,
  TabRecord,
  TabIcon,
  PaletteColor,
  MenuItem
> = {
  data: {
    mode: STUDIO_TAB_KIND_MODE.data,
    title: tabTitle,
    icon: (tab) => {
      const tail = pathTail(tab.path);
      return (tail && KIND_ICON[tail.kind]) || 'table';
    },
    railColor,
    defaultState: () => defaultDataTabState(useSettingsStore().data.defaultPageSize),
    duplicateState: (tab: DataTabRecord): DataTabState => defaultDataTabState(tab.state.pageSize),
    isDirty: (tabId) => usePendingChangesStore().hasPending(tabId),
    dropResources: dropGridPagesForTab,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(dataTabStateSchema),
  },
  definition: {
    mode: STUDIO_TAB_KIND_MODE.definition,
    title: tabTitle,
    icon: () => 'file-code',
    railColor,
    defaultState: () => defaultDefinitionTabState(),
    duplicateState: (_tab: DefinitionTabRecord): DefinitionTabState => defaultDefinitionTabState(),
    dropResources: noDrop,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(definitionTabStateSchema),
  },
  console: {
    mode: STUDIO_TAB_KIND_MODE.console,
    title: tabTitle,
    icon: () => 'terminal',
    railColor,
    defaultState: () => defaultConsoleTabState(),
    // A duplicate is an unsaved copy of the same query.
    duplicateState: (_tab: ConsoleTabRecord): ConsoleTabState => defaultConsoleTabState(),
    isDirty: (tabId) => hasOpenTransaction(tabId),
    dropResources: dropConsoleResultPagesForTab,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(consoleTabStateSchema),
  },
  document: {
    mode: STUDIO_TAB_KIND_MODE.document,
    title: tabTitle,
    icon: () => 'json',
    railColor,
    defaultState: () => defaultDocumentTabState(useSettingsStore().data.defaultPageSize),
    duplicateState: (tab: DocumentTabRecord): DocumentTabState =>
      defaultDocumentTabState(tab.state.pageSize),
    isDirty: isEditDirty,
    dropResources: dropDocumentPagesForTab,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(documentTabStateSchema),
  },
  keyvalue: {
    mode: STUDIO_TAB_KIND_MODE.keyvalue,
    title: tabTitle,
    // A 'keyvalue' tab is a redis key or s3 object; pathTail's node kind tells which.
    icon: (tab) => (pathTail(tab.path)?.kind === 'object' ? 'file' : 'symbol-key'),
    railColor,
    defaultState: () => defaultKeyValueTabState(useSettingsStore().data.defaultPageSize),
    duplicateState: (tab: KeyValueTabRecord): KeyValueTabState =>
      defaultKeyValueTabState(tab.state.pageSize),
    isDirty: isEditDirty,
    dropResources: dropKeyValuePagesForTab,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(keyValueTabStateSchema),
  },
  stream: {
    mode: STUDIO_TAB_KIND_MODE.stream,
    title: tabTitle,
    icon: () => 'broadcast',
    railColor,
    defaultState: () => defaultStreamTabState(useSettingsStore().data.defaultPageSize),
    duplicateState: (tab: StreamTabRecord): StreamTabState =>
      defaultStreamTabState(tab.state.pageSize),
    dropResources: dropStreamPagesForTab,
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(streamTabStateSchema),
  },
  browse: {
    mode: STUDIO_TAB_KIND_MODE.browse,
    title: tabTitle,
    icon: () => 'list-tree',
    railColor,
    defaultState: () => defaultBrowseTabState(),
    duplicateState: (_tab: BrowseTabRecord): BrowseTabState => defaultBrowseTabState(),
    // The split preview keys its page under `${tabId}::preview`; dropResources frees both.
    dropResources: (id) => dropKeyValuePagesForTab(`${id}::preview`),
    menuExtras: revealInProjectPanel,
    parseState: parseStateWith(browseTabStateSchema),
  },
  'http-request': {
    mode: STUDIO_TAB_KIND_MODE['http-request'],
    title: (tab) => httpRequestTitle((tab as HttpRequestTabRecord).state),
    icon: () => 'globe',
    // No connection, so no rail.
    railColor: () => undefined,
    defaultState: () => defaultHttpRequestTabState(),
    // Duplicate keeps the request. Deep-copy headers/urlEncoded/formData; clear `itemId` so
    // openTab's reuse lookup does not activate the copy.
    duplicateState: (tab: HttpRequestTabRecord): HttpRequestTabState => ({
      ...tab.state,
      itemId: null,
      name: '',
      headers: tab.state.headers.map((h) => ({ ...h })),
      urlEncoded: tab.state.urlEncoded.map((f) => ({ ...f })),
      formData: tab.state.formData.map((f) => ({ ...f })),
      binaryFile: tab.state.binaryFile ? { ...tab.state.binaryFile } : null,
    }),
    // Response lives in views/httprequest/state.ts's runtime store; no page store to drop.
    isDirty: (id) => studioDeps().isRequestDirty(id),
    confirmClose: (id) => studioDeps().confirmRequestClose(id),
    dropResources: noDrop,
    // No project panel to reveal into; incognito is the one appended item.
    menuExtras: incognitoMenuExtras,
    parseState: parseStateWith(httpRequestTabStateSchema),
    // Answers a question about an unseen tab; gRPC is left out since every call has a body.
    badge: (tab) =>
      hasRequestBody((tab as HttpRequestTabRecord).state)
        ? { icon: 'symbol-namespace', tooltip: t('studio.tabs.requestHasBody.tooltip') }
        : null,
  },
  'grpc-request': {
    mode: STUDIO_TAB_KIND_MODE['grpc-request'],
    title: (tab) => grpcRequestTitle((tab as GrpcRequestTabRecord).state),
    // Distinct from 'globe' in a strip holding both kinds.
    icon: () => 'symbol-interface',
    // No connection, so no rail.
    railColor: () => undefined,
    defaultState: () => defaultGrpcRequestTabState(),
    // Like 'http-request': the state is the request, so a duplicate keeps it.
    duplicateState: (tab: GrpcRequestTabRecord): GrpcRequestTabState => ({
      ...tab.state,
      itemId: null,
      name: '',
      importPaths: [...tab.state.importPaths],
      metadata: tab.state.metadata.map((m) => ({ ...m })),
    }),
    // Runtime and running call live in views/grpcrequest/state.ts, freed by
    // registerTabRuntimeCleanup.
    isDirty: (id) => studioDeps().isRequestDirty(id),
    confirmClose: (id) => studioDeps().confirmRequestClose(id),
    dropResources: noDrop,
    // No project panel to reveal into; incognito only, as 'http-request'.
    menuExtras: incognitoMenuExtras,
    parseState: parseStateWith(grpcRequestTabStateSchema),
  },
  // Environments editor: no state, one fixed `path`, so openTab's `reuse: true` yields one per
  // workspace.
  'environments-editor': {
    mode: STUDIO_TAB_KIND_MODE['environments-editor'],
    title: () => t('common.module.variables.label'),
    icon: () => ICON.variables,
    railColor: () => undefined,
    defaultState: (): EnvironmentsTabState => ({}),
    // Nothing to vary: a duplicate is the same tab.
    duplicateState: (): EnvironmentsTabState => ({}),
    // The environment list lives in the environments store; this tab owns none.
    dropResources: noDrop,
    menuExtras: () => [],
    parseState: parseStateWith(environmentsTabStateSchema),
  },
};

// Restore only: a saved `variable-set` or `environments` row comes back as the environments editor.
// Drop at v0.4.0 (minor bump rule).
export function restoreLegacyVariableTabs<T extends { kind: string; path: string; state: unknown }>(
  rows: readonly T[],
): T[] {
  const out: T[] = [];
  let seen = rows.some((r) => r.kind === 'environments-editor');
  for (const row of rows) {
    if (row.kind !== 'variable-set' && row.kind !== 'environments') {
      out.push(row);
      continue;
    }
    if (seen) continue;
    seen = true;
    out.push({ ...row, kind: 'environments-editor', path: 'environments', state: {} } as T);
  }
  return out;
}
