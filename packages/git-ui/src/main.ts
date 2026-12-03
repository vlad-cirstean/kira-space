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
  /** `false` while backgrounded defers CommitGrid's generation-triggered rebuild to one catch-up
   * on the next `true`. Graph view only; see `graphVisibility.ts`. */
  setVisible?(visible: boolean): void;
  /** An omitted key is left as is. */
  update?(next: { dateFormat?: DateFormat; repoHead?: RepoHead }): void;
  /** Review view only; `null` hides it. */
  setWorkingChanges?(section: ReviewWorkingSection | null): void;
}

export interface MountOptions {
  readonly transport: Transport;
  readonly viewState: ViewStateStore;
  /** Which root mounts; defaults to `"graph"`. */
  readonly view?: 'graph' | 'review';
  /** Review view only: the cold-bootstrap arm (see `ReviewView.vue`). `undefined`/`null` is no
   * branch yet. */
  readonly target?: ReviewTarget | null;
  /** With `view === "review"` and a `target`: the view stays on it, with no back, swap, base
   * pick, `review.target` push or session resume/save. */
  readonly lockTarget?: boolean;
  /** Review view only: receives a handle that opens a file's diff. */
  readonly onReviewApi?: (api: ReviewApi) => void;
  /** Review view only: binds Alt+F8 / Shift+Alt+F8 to next / previous file; off for sidebars
   * sharing a window. */
  readonly reviewShortcuts?: boolean;
  /** Graph view only: mirrors `target` for a palette command fired while the webview was cold. */
  readonly pendingUiAction?: {
    action: UiActionKind;
    target?: { repoId: string; sha: string };
  } | null;
  /** Graph view only: read once at mount, preferred over `PersistedViewState.dateFormat`; later
   * changes arrive through `MountHandle.update`. */
  readonly dateFormat?: DateFormat;
  /** Graph view only; absent where the host has none, so the failure banner names it in text. */
  readonly onShowOperations?: () => void;
  readonly repoHead?: RepoHead;
  /** Review view only: keeps filter, selection, expanded rows and scroll across an unmount; the
   * host drops the `key` prefix. */
  readonly keep?: { readonly state: KeptViewState; readonly key: string };
}

/** Mounts the app shell; `viewState` keeps scroll/selection/loaded-row state across an unmount. */
export function mount(container: Element, opts: MountOptions): MountHandle {
  // Perf budgets measure from navigation start; this marks the bundle parsed. App.vue and
  // ReviewView.vue mark first-paint.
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
  // MountRoot adds the one TooltipProvider every Tooltip trio needs: git-ui is its own Vue app.
  // Shallow: `transport`/`viewState` must not be proxied.
  const rootProps = shallowReactive<Record<string, unknown>>(
    view === 'review'
      ? { ...rest, target, lockTarget, onReviewApi, reviewShortcuts, repoHead }
      : { ...rest, pendingUiAction, dateFormat, showOperations: onShowOperations, repoHead },
  );
  const app: VueApp = createApp(MountRoot, {
    root: view === 'review' ? ReviewView : AppRoot,
    rootProps,
  });
  // Scoped to this app instance: several workspaces' graphs mount and background independently.
  app.use(i18n);
  // git-ui has no Pinia of its own, so dirty dialogs ask through the host's confirm store.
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
