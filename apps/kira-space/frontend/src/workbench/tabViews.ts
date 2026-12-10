import ScriptRunView from '@workbench/automations/runs/ScriptRunView.vue';
import EnvironmentsView from '@workbench/environments/EnvironmentsView.vue';
import TerminalTabView from '@workbench/terminal/TerminalTabView.vue';
import { type Component, defineAsyncComponent } from 'vue';
import type { TabKind } from '../state/tabDomain';

const lazy = (load: () => Promise<Component>): Component => defineAsyncComponent(load);

// Component half of the tab-kind registry (state/tabKinds.ts), split off since state/ to workbench/
// is a lint-forbidden edge. Studio and repo views load on first tab open: they are not part of the
// first paint (the ADE board).
export const TAB_VIEWS: Record<TabKind, Component> = {
  'repo-graph': lazy(() => import('../views/repo/RepoGraphView.vue')),
  'repo-file': lazy(() => import('../views/repo/RepoFileView.vue')),
  'local-file': lazy(() => import('../views/repo/LocalFileView.vue')),
  'repo-diff': lazy(() => import('../views/repo/RepoDiffView.vue')),
  'repo-multi-diff': lazy(() => import('../views/repo/RepoMultiDiffView.vue')),
  terminal: TerminalTabView,
  'script-run': ScriptRunView,
  data: lazy(() => import('../studio/views/grid/DataView.vue')),
  definition: lazy(() => import('../studio/views/definition/DefinitionView.vue')),
  console: lazy(() => import('../studio/views/console/ConsoleTabView.vue')),
  document: lazy(() => import('../studio/views/documents/DocumentView.vue')),
  keyvalue: lazy(() => import('../studio/views/keyvalue/KeyValueView.vue')),
  stream: lazy(() => import('../studio/views/stream/StreamView.vue')),
  browse: lazy(() => import('../studio/views/browse/BrowseView.vue')),
  'http-request': lazy(() => import('../studio/views/httprequest/HttpRequestView.vue')),
  'grpc-request': lazy(() => import('../studio/views/grpcrequest/GrpcRequestView.vue')),
  'environments-editor': EnvironmentsView,
};
