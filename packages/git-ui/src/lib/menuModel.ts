/** `MenuItem`/`MenuSection` from the menu builders (`rowMenuModel.ts`), plus
 * `sectionsToMenuItems`. */
import type { MenuItem as StoreMenuItem } from '@workbench/state/contextMenu';

export interface MenuItem {
  readonly id: string;
  readonly label: string;
  readonly disabled: boolean;
  /** Wired to `aria-describedby`, not only a hover-only `title`. */
  readonly disabledReason: string | undefined;
  readonly icon?: string;
  readonly danger?: boolean;
  /** Secondary muted line under the label. A second line, not the right-aligned `.shortcut` slot: the text is a
   *  sentence and would truncate in a 260px panel. */
  readonly detail?: string;
}

export interface MenuSection {
  readonly items: readonly MenuItem[];
}

/** `undefined` only when no item is enabled. */
export function enabledNeighbour(
  items: readonly MenuItem[],
  fromId: string | undefined,
  direction: 1 | -1,
): string | undefined {
  if (items.length === 0) return undefined;
  const startIndex = fromId === undefined ? -1 : items.findIndex((item) => item.id === fromId);
  for (let step = 1; step <= items.length; step++) {
    const index = (((startIndex + direction * step) % items.length) + items.length) % items.length;
    const candidate = items[index];
    if (candidate && !candidate.disabled) return candidate.id;
  }
  return undefined;
}

export function firstEnabled(items: readonly MenuItem[]): string | undefined {
  return items.find((item) => !item.disabled)?.id;
}

/** Sections to the shared context menu's item model: a separator between sections, the disabled
 *  reason as the item's hint, `onSelect` called with the git item id. */
export function sectionsToMenuItems(
  sections: readonly MenuSection[],
  onSelect: (id: string) => void | Promise<void>,
): StoreMenuItem[] {
  const out: StoreMenuItem[] = [];
  sections.forEach((section, index) => {
    if (index > 0 && section.items.length > 0) out.push({ type: 'separator' });
    for (const item of section.items) {
      out.push({
        type: 'item',
        id: item.id,
        label: item.label,
        detail: item.detail,
        icon: item.icon,
        danger: item.danger,
        disabled: item.disabled,
        hint: item.disabled ? item.disabledReason : undefined,
        run: () => onSelect(item.id),
      });
    }
  });
  return out;
}
