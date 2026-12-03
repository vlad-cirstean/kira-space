import type { TabScope } from '@shared/domain/tabs';
import type { Component } from 'vue';

// Generic contract `state/tabKinds.ts` instantiates; a package cannot import the app's types.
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
  defaultState(): Extract<R, { kind: K }>['state'];
  /** Normalizes a restored record's raw `state`; `null` means unparseable, reset to
   * `defaultState()`. */
  parseState(raw: unknown): Extract<R, { kind: K }>['state'] | null;
  /** Same target, fresh default state; some kinds keep a field from the source. */
  duplicateState(tab: Extract<R, { kind: K }>): Extract<R, { kind: K }>['state'];
  /** True while unsaved work exists; closing asks to discard first. */
  isDirty?(tabId: string): boolean;
  /** Own close question for a dirty tab; true closes. Absent: generic discard confirm. */
  confirmClose?(tabId: string): Promise<boolean>;
  dropResources(tabId: string): void;
  menuExtras(tab: R): Menu[];
  badge?(tab: R): { icon: string; tooltip: string } | null;
  /** One kind per app (`repo-graph`): pinned tabs sort first and guard close/move. */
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

// Shared parseState shape (safeParse, `.data`, else `null`) so each entry names only its schema.
export function parseStateWith<S>(schema: {
  safeParse(raw: unknown): { success: true; data: S } | { success: false };
}): (raw: unknown) => S | null {
  return (raw) => {
    const result = schema.safeParse(raw);
    return result.success ? result.data : null;
  };
}
