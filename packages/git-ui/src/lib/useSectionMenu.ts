import {
  type ContextMenuOptions,
  type MenuItem,
  useContextMenuStore,
} from '@workbench/state/contextMenu';
import { type MenuSection, sectionsToMenuItems } from './menuModel.ts';

interface SectionMenuOptions extends ContextMenuOptions {
  title?: string;
}

export function useSectionMenu() {
  const store = useContextMenuStore();

  function itemsFor(
    sections: readonly MenuSection[],
    onSelect: (id: string) => void | Promise<void>,
    title?: string,
  ): MenuItem[] {
    const items = sectionsToMenuItems(sections, onSelect);
    return title === undefined ? items : [{ type: 'label', label: title }, ...items];
  }

  function openAtPoint(
    x: number,
    y: number,
    sections: readonly MenuSection[],
    onSelect: (id: string) => void | Promise<void>,
    options: SectionMenuOptions = {},
  ): void {
    store.openContextMenuAt(x, y, itemsFor(sections, onSelect, options.title), options);
  }

  function openAt(
    event: MouseEvent,
    sections: readonly MenuSection[],
    onSelect: (id: string) => void | Promise<void>,
    options: SectionMenuOptions = {},
  ): void {
    event.preventDefault();
    openAtPoint(event.clientX, event.clientY, sections, onSelect, options);
  }

  function openFromButton(
    event: MouseEvent,
    sections: readonly MenuSection[],
    onSelect: (id: string) => void | Promise<void>,
    options: SectionMenuOptions = {},
  ): void {
    store.openContextMenuFor(
      event.currentTarget as Element,
      itemsFor(sections, onSelect, options.title),
      options,
    );
  }

  return { itemsFor, openAtPoint, openAt, openFromButton, close: store.closeContextMenu };
}
