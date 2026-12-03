import type { TabScope } from '@shared/domain/tabs';
import type { Component } from 'vue';

// Generic contract the app's `state/tabKinds.ts` instantiates with kind union `K`, record union
// `R`, `Icon`, rail colour and `MenuItem`: a package cannot import the app's types.
export interface TabKindDef<
  K extends string,
  R extends { kind: string; state: unknown },
  Icon,
  Color,
  Menu,
> {
  mode: TabScope;
  title(tab: R): string;
  icon(tab: R): Icon;
  railColor(tab: R): Color | undefined;
  /** A brand-new tab of this kind, opened with nothing to inherit. */
  defaultState(): Extract<R, { kind: K }>['state'];
  /** Normalizes a restored record's raw `state` through the kind's schema. `null` is
   * unparseable: hydrateTabs resets the row to `defaultState()`. */
  parseState(raw: unknown): Extract<R, { kind: K }>['state'] | null;
  /** "Same target, fresh default state" for most kinds — some keep one field from the source. */
  duplicateState(tab: Extract<R, { kind: K }>): Extract<R, { kind: K }>['state'];
  /** True while the tab holds unsaved work (pending grid edits, a dirty edit buffer); closing it
   *  asks to discard first. Absent for a kind that never holds any. */
  isDirty?(tabId: string): boolean;
  /** Asks this kind's own close question for a dirty tab (Save, Discard, Cancel). True closes it.
   *  Absent: the generic discard confirm asks. Called only when `isDirty` is true. */
  confirmClose?(tabId: string): Promise<boolean>;
  /** Frees whichever page store this kind populated (a no-op miss for a kind with none). */
  dropResources(tabId: string): void;
  /** Appended to the tab strip's own generic context-menu items. */
  menuExtras(tab: R): Menu[];
  /** A small state mark after the tab's title — undefined for a kind with nothing to flag. */
  badge?(tab: R): { icon: string; tooltip: string } | null;
  /** True for exactly one kind per app (`repo-graph`): pinned tabs sort first and close/move
   * guard against it. Absent, not `false`, otherwise. */
  pinned?: true;
  /** View stays mounted, hidden, from first activation until the tab closes. */
  keepMounted?: true;
}

export type TabKindRegistry<
  K extends string,
  R extends { kind: string; state: unknown },
  Icon,
  Color,
  Menu,
> = {
  readonly [P in K]: TabKindDef<P, R, Icon, Color, Menu>;
};

export type TabViewMap<K extends string> = Record<K, Component>;

// Shared parseState shape (safeParse, `.data` on success, `null` on failure), so each registry
// entry names only its schema.
export function parseStateWith<S>(schema: {
  safeParse(raw: unknown): { success: true; data: S } | { success: false };
}): (raw: unknown) => S | null {
  return (raw) => {
    const result = schema.safeParse(raw);
    return result.success ? result.data : null;
  };
}
