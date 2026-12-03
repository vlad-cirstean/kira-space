import type { ShortcutId } from '@shared/domain/shortcuts';
import type { TextPart } from '@theme/varText';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { useFocusReturn } from '../behaviour/focus';

/** Reselecting the current option is a no-op unless `rerun`. */
export interface MenuRadioOption {
  type: 'option';
  id: string;
  /** Host `data-testid`; defaults to `menu-item-${id}`. */
  testId?: string;
  /** Unique within the radio; `null` is the "none" option. */
  value: string | null;
  label: string;
  /** `label` carries the plain text. */
  parts?: readonly TextPart[];
  /** A second, muted line under the label. */
  detail?: string;
  /** Renders a small color swatch in the icon column. */
  swatch?: string;
  disabled?: boolean;
  rerun?: boolean;
  /** Also the reason a `disabled` option is blocked. */
  hint?: string | readonly TextPart[];
  run(): void | Promise<void>;
}

export type MenuItem =
  | {
      type: 'item';
      id: string;
      /** Host `data-testid`; defaults to `menu-item-${id}`. May repeat across items. */
      testId?: string;
      label: string;
      /** `label` carries the plain text. */
      parts?: readonly TextPart[];
      /** A second, muted line under the label. */
      detail?: string;
      icon?: string;
      swatch?: string;
      danger?: boolean;
      disabled?: boolean;
      /** Goes through the shared Tooltip trio, inheriting its open-delay/rearm behavior. */
      hint?: string | readonly TextPart[];
      /** By id, never a display string: a typo is a type error and the printed key cannot drift
       * from the key that runs. */
      shortcut?: ShortcutId;
      run(): void | Promise<void>;
    }
  | {
      type: 'submenu';
      id: string;
      testId?: string;
      label: string;
      icon?: string;
      items: MenuItem[];
    }
  | { type: 'separator' }
  /** `value` (null: none) marks the current one. Separators between option runs stay inside the
   * group. */
  | {
      type: 'radio';
      id: string;
      value: string | null;
      items: readonly (MenuRadioOption | { type: 'separator' })[];
    }
  /** An on/off row; draws the primitive's check when `checked`. */
  | {
      type: 'checkbox';
      id: string;
      testId?: string;
      label: string;
      icon?: string;
      checked: boolean;
      disabled?: boolean;
      hint?: string | readonly TextPart[];
      /** For a facet list toggled several times in a row. */
      keepOpen?: boolean;
      run(): void | Promise<void>;
    }
  | { type: 'label'; label: string };

export interface ContextMenuOptions {
  /** Runs on close when the invoking element is gone (a virtual row scrolled away); focus the
   * owning list. */
  onRestoreFocus?: () => void;
}

export const useContextMenuStore = defineStore('contextMenu', () => {
  const state = reactive({
    open: false,
    x: 0,
    y: 0,
    items: [] as MenuItem[],
  });
  const focusReturn = useFocusReturn();
  let onRestoreFocus: (() => void) | undefined;
  const pendingAfterClose: (() => void)[] = [];

  // A dropdown under a button (TabStrip's "+") has no MouseEvent to read clientX/clientY from.
  function openContextMenuAt(
    x: number,
    y: number,
    items: MenuItem[],
    options?: ContextMenuOptions,
  ): void {
    if (!state.open) focusReturn.capture();
    onRestoreFocus = options?.onRestoreFocus;
    state.items = items;
    state.x = x;
    state.y = y;
    state.open = true;
  }

  function openContextMenu(ev: MouseEvent, items: MenuItem[], options?: ContextMenuOptions): void {
    openContextMenuAt(ev.clientX, ev.clientY, items, options);
  }

  function openContextMenuFor(el: Element, items: MenuItem[], options?: ContextMenuOptions): void {
    const rect = el.getBoundingClientRect();
    openContextMenuAt(rect.left, rect.bottom, items, options);
  }

  function closeContextMenu(): void {
    state.open = false;
  }

  function restoreFocus(): void {
    const fallback = onRestoreFocus;
    onRestoreFocus = undefined;
    focusReturn.restore(fallback);
  }

  /** For an item that moves focus itself (inline rename): the open menu traps focus, and closing
   * would take it back. */
  function afterClose(fn: () => void): void {
    if (state.open) pendingAfterClose.push(fn);
    else fn();
  }

  /** Called by the menu once its close has finished. */
  function runAfterClose(): void {
    const pending = pendingAfterClose.splice(0);
    for (const fn of pending) fn();
  }

  return {
    ...toRefs(state),
    openContextMenuAt,
    openContextMenu,
    openContextMenuFor,
    closeContextMenu,
    restoreFocus,
    afterClose,
    runAfterClose,
  };
});

// Dispatches through the right-click's menu-builder, so printed shortcut and action are one object
// and `disabled` gating holds.
function findShortcutItem(items: MenuItem[], id: ShortcutId): MenuItem | undefined {
  for (const item of items) {
    if (item.type === 'item' && item.shortcut === id && !item.disabled) return item;
    if (item.type === 'submenu') {
      const sub = item.items.find((s) => s.type === 'item' && s.shortcut === id && !s.disabled);
      if (sub) return sub;
    }
  }
  return undefined;
}

export function runMenuShortcut(items: MenuItem[], id: ShortcutId): boolean {
  const item = findShortcutItem(items, id);
  if (item?.type !== 'item') return false;
  void item.run();
  return true;
}
