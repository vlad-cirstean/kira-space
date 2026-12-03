import type { ComputedRef, InjectionKey, Ref } from 'vue';
import { inject } from 'vue';
import type { MenuItem } from './state/contextMenu';
import type { TabKindRegistry, TabViewMap } from './tabs/types';

// The seam MainView/TabStrip/WorkbenchShell/TitleBar/StatusBar share instead of importing an app's
// `state/tabs`/`state/tabKinds`/`state/mode`(`workspace`): a `provide`/`inject` host object the
// app builds once in `App.vue` from its real stores/registries.
//
// Two string unions, as two type parameters (one `K` for both fails on `TabKindRegistry`'s
// invariance in its kind parameter): `WK`, the workspace key (`AppMode`/`WorkspaceKey`, what
// `activeWorkspace`/`tabsForWorkspace` scope by), and the tab kind, read off `R['kind']` since every
// `TabRecord` union carries it as its discriminant.
export interface TabLike {
  id: string;
  kind: string;
  state: unknown;
  active: boolean;
}

/** The axis generic components call on the tabs store: `activeWorkspace`-scoped, kind-registry
 *  aware. A structural subset of `createTabsStore`'s `TabsStoreActions<K, R>`, so a host built from
 *  the app's Pinia store satisfies it by shape with no adapter. */
export interface WorkbenchTabsHost<WK extends string, R extends TabLike> {
  readonly tabs: readonly R[];
  readonly activeIdByWorkspace: Record<WK, string | null>;
  isPreview(id: string): boolean;
  tabsForWorkspace(key: WK): R[];
  activateTab(id: string): void;
  closeTab(id: string): void;
  closeOthers(id: string): void;
  closeToTheRight(id: string): void;
  closeAll(key: WK): void;
  duplicateTab(id: string): unknown;
  moveTab(fromId: string, toId: string): void;
  promoteTab(id: string): void;
}

/** A tab's icon resolved into the shape `TabStrip.vue` renders: the app's `TabIcon`
 *  (`string | { filePath }`) becomes `{ codicon }` or `{ fileStyle }` (as `RepoTreeRow.vue`'s
 *  seti-icon `mask-image` style object for a `repo-file` tab). */
export type TabIconRender = { codicon: string } | { fileStyle: Record<string, string> };

/** What `TabStrip.vue` reads of a kind. A capability a host omits hides the matching affordance. */
export interface TabStripKind<R extends TabLike> {
  pinned?: true;
  title(tab: R): string;
  menuExtras(tab: R): MenuItem[];
}

export interface TabStripTabs<WK extends string, R extends TabLike> {
  readonly activeIdByWorkspace: Record<WK, string | null>;
  tabsForWorkspace(key: WK): R[];
  activateTab(id: string): void;
  isPreview?(id: string): boolean;
  promoteTab?(id: string): void;
  closeTab?(id: string): void;
  closeOthers?(id: string): void;
  closeToTheRight?(id: string): void;
  closeAll?(key: WK): void;
  duplicateTab?(id: string): unknown;
  moveTab?(fromId: string, toId: string): void;
  /** Closes the selected tabs together (multi-select). */
  closeTabs?(ids: readonly string[]): void;
  /** Moves the selected tabs as one block, strip order kept, to toId's slot (multi-select). */
  moveTabs?(ids: readonly string[], toId: string): void;
}

/** Where a tab dropped outside the window landed, in client coordinates (CSS px). */
export interface TabDropPoint {
  clientX: number;
  clientY: number;
  grabX: number;
  grabY: number;
  innerWidth: number;
  innerHeight: number;
}

/** Moving tabs to another window. A strip given none has no move menu. */
export interface TabWindowMove<R extends TabLike> {
  /** Whether this tab may leave the window at all. */
  canMove(tab: R): boolean;
  /** Whether dragging a tab out of the window works here (false on Linux Wayland). */
  readonly dragOut: Readonly<Ref<boolean>>;
  /** The other live windows, numbered as the tab menu names them. */
  readonly targets: Readonly<Ref<readonly { key: string; number: number }[]>>;
  move(
    tabs: readonly R[],
    to: { newWindow: true } | { target: string } | { drop: TabDropPoint },
  ): Promise<void>;
}

/** The narrow seam `TabStrip.vue` consumes: `WorkbenchHost` extends it, and a module with its own
 *  tab model (ade) implements only this. */
export interface TabStripHost<WK extends string, R extends TabLike> {
  readonly activeWorkspace: ComputedRef<WK>;
  readonly tabs: TabStripTabs<WK, R>;
  readonly kinds: { readonly [kind: string]: TabStripKind<R> | undefined };
  iconFor(tab: R): TabIconRender;
  railColorFor(tab: R): string | undefined;
  /** Names this strip's multi-select set (Cmd/Ctrl-click, Shift-click); absent turns it off. */
  readonly selectionScope?: string;
  /** Tear-off and "Move to window"; absent hides both. */
  windowMove?: TabWindowMove<R>;
  /** A trailing mark after the tab title — a kind-supplied `badge()` member
   *  (`TAB_KINDS[tab.kind].badge`), where a kind declares one. */
  tabBadge?(tab: R): { icon: string; tooltip: string } | null;
  /** A leading mark before the tab title, uniform across kinds (the incognito eye glyph); neither
   *  `iconFor` nor the trailing `tabBadge` covers it. */
  tabIndicator?(tab: R): { icon: string; tooltip: string } | null;
}

export interface WorkbenchHost<WK extends string, R extends TabLike> extends TabStripHost<WK, R> {
  readonly tabs: WorkbenchTabsHost<WK, R>;
  readonly kinds: TabKindRegistry<R['kind'], R, unknown, unknown, MenuItem>;
  readonly views: TabViewMap<R['kind']>;
}

// An InjectionKey carries one concrete type; the app's WK/R instantiation is narrowed at
// useWorkbenchHost's call site, since no key type parameter spells "any instantiation".
// biome-ignore lint/suspicious/noExplicitAny: see above.
type AnyWorkbenchHost = WorkbenchHost<any, any>;

export const workbenchHostKey = Symbol('workbenchHost') as InjectionKey<AnyWorkbenchHost>;

export function useWorkbenchHost<
  WK extends string = string,
  R extends TabLike = TabLike,
>(): WorkbenchHost<WK, R> {
  const host = inject(workbenchHostKey);
  if (!host) {
    throw new Error('useWorkbenchHost() called with no WorkbenchHost provided (App.vue)');
  }
  return host as WorkbenchHost<WK, R>;
}
