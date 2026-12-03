import type { Transport, UiActionKind } from '@kira/git-ipc';
import { i18n } from '@theme/i18n';
import { provideShellServices } from '@workbench/bootstrapShell';
import { queryClient } from '@workbench/state/queryClient';
import { KEPT_VIEW_STATE_KEY, type KeptViewState } from '@workbench/state/viewState';
import { createApp, shallowReactive, shallowRef, type App as VueApp } from 'vue';
import AppRoot from './App.vue';
import type { RepoHead } from './components/GitViewHead.vue';
import ReviewView from './components/review/ReviewView.vue';
import { GRAPH_VISIBLE_KEY } from './graphVisibility.ts';
import { REVIEW_KEEP_KEY } from './lib/reviewKeep.ts';
import MountRoot from './MountRoot.vue';
import type { ReviewApi, ReviewTarget, ReviewWorkingSection } from './state/review.ts';
import type { DateFormat, ViewStateStore } from './state/viewState.ts';

export interface MountHandle {
  unmount(): void;
  /** `false` while backgrounded (host hidden but kept mounted) lets `CommitGrid.vue`'s generation-triggered rebuild defer to one catch-up on the next `true`. Graph view only; callers that never call it keep always-visible behavior. See `graphVisibility.ts`. */
  setVisible?(visible: boolean): void;
  /** Pushes new `dateFormat`/`repoHead` into the mounted view; an omitted key is left as is. */
  update?(next: { dateFormat?: DateFormat; repoHead?: RepoHead }): void;
  /** Review view only: the uncommitted-changes section under the Files list; `null` hides it. */
  setWorkingChanges?(section: ReviewWorkingSection | null): void;
}

export interface MountOptions {
  readonly transport: Transport;
  readonly viewState: ViewStateStore;
  /** Which root to mount: `AppRoot` (the panel) or `ReviewView` (the sidebar). Defaults to `"graph"`. */
  readonly view?: 'graph' | 'review';
  /** Review view only: the cold-bootstrap arm of how the view learns which branch to review (see `ReviewView.vue`). `undefined`/`null` is "no branch yet". */
  readonly target?: ReviewTarget | null;
  /** Only meaningful when `view === "review"` with a `target`: the view stays on it. No back,
   *  swap or base pick, no `review.target` push, no session resume or save. */
  readonly lockTarget?: boolean;
  /** Only meaningful when `view === "review"`: receives a handle that opens a file's diff, as a click in the Files pane does. */
  readonly onReviewApi?: (api: ReviewApi) => void;
  /** Review view only: binds Alt+F8 / Shift+Alt+F8 to the next / previous file to review. Off for sidebars that share a window with other mounts. */
  readonly reviewShortcuts?: boolean;
  /** Graph view only: mirror of `target` above, for a palette command that fired while the graph webview was cold (`panelView.ts`'s `#pendingUiAction`). `undefined`/`null` means none pending. */
  readonly pendingUiAction?: {
    action: UiActionKind;
    target?: { repoId: string; sha: string };
  } | null;
  /** Graph view only: Kira Space's app-wide `appearance.dateFormat`, read once at mount and preferred over `PersistedViewState.dateFormat` (`App.vue`'s `bootstrap()`). Absent keeps the stored value or `'relative'`. Later changes arrive through `MountHandle.update`. */
  readonly dateFormat?: DateFormat;
  /** Only meaningful when `view === "graph"` — opens the host's Operations log. Absent where
   *  the host has none; the failure banner then names it in text instead. */
  readonly onShowOperations?: () => void;
  /** Repo identity for the view head above the toolbar (graph and review views). */
  readonly repoHead?: RepoHead;
  /** Review view only: keeps filter, selection, expanded rows and scroll across an unmount.
   * Every entry key starts with `key`; the host drops that prefix. */
  readonly keep?: { readonly state: KeptViewState; readonly key: string };
}

/** Mounts the app shell into `container`, wired to `transport` and `viewState`; `viewState` keeps scroll/selection/loaded-row state across an unmount. The host's injected initial state says which root `view` mounts. */
export function mount(container: Element, opts: MountOptions): MountHandle {
  // Perf budgets measure from navigation start; this marks where the app's bundle has parsed and begun mounting. App.vue and ReviewView.vue each mark first-paint.
  performance.mark('kira:page-parsed');
  performance.measure('kira:page-parsed', undefined, 'kira:page-parsed');

  const {
    view = 'graph',
    target,
    lockTarget,
    onReviewApi,
    reviewShortcuts,
    pendingUiAction,
    dateFormat,
    onShowOperations,
    repoHead,
    keep,
    ...rest
  } = opts;
  // MountRoot wraps the root in the one TooltipProvider every Tooltip trio here needs: git-ui is its own Vue app, so no host provider reaches it.
  // Shallow: `transport`/`viewState` must not be proxied; `update` swaps top-level props.
  const rootProps = shallowReactive<Record<string, unknown>>(
    view === 'review'
      ? { ...rest, target, lockTarget, onReviewApi, reviewShortcuts, repoHead }
      : { ...rest, pendingUiAction, dateFormat, showOperations: onShowOperations, repoHead },
  );
  const app: VueApp = createApp(MountRoot, {
    root: view === 'review' ? ReviewView : AppRoot,
    rootProps,
  });
  // Scoped to this app instance, not module-level: several workspaces' graphs can be mounted and backgrounded independently. A no-op provide for a `"review"` mount is harmless.
  app.use(i18n);
  // Dirty dialogs ask through the host's confirm store (git-ui has no Pinia of its own).
  provideShellServices(app, queryClient);
  if (view === 'review' && keep) {
    app.provide(KEPT_VIEW_STATE_KEY, keep.state);
    app.provide(REVIEW_KEEP_KEY, keep.key);
  }
  const graphVisible = shallowRef(true);
  app.provide(GRAPH_VISIBLE_KEY, graphVisible);
  container.classList.add('h-full', 'w-full', 'overflow-hidden');
  app.mount(container);
  return {
    unmount(): void {
      app.unmount();
      container.classList.remove('h-full', 'w-full', 'overflow-hidden');
    },
    setVisible(visible: boolean): void {
      graphVisible.value = visible;
    },
    setWorkingChanges(section): void {
      if (view === 'review') rootProps.workingChanges = section;
    },
    update(next): void {
      if (next.repoHead !== undefined) rootProps.repoHead = next.repoHead;
      if (next.dateFormat !== undefined && view !== 'review')
        rootProps.dateFormat = next.dateFormat;
    },
  };
}
