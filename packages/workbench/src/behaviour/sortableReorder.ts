import { useEventListener } from '@vueuse/core';
import { computed, nextTick, type Ref, shallowRef, watch } from 'vue';
import { useDraggable } from 'vue-draggable-plus';
import { shortcutFor } from '../shortcuts/keys';

export const SORTABLE_GHOST_CLASS = 'opacity-50';

/** Shared by Sortable and the virtualized tree. */
export const DRAG_TOLERANCE_PX = 4;

/** Moves to toId's pre-splice index, createTabsStore.moveTab's rule. */
export function moveId(ids: readonly string[], fromId: string, toId: string): string[] {
  const from = ids.indexOf(fromId);
  const to = ids.indexOf(toId);
  if (from < 0 || to < 0 || from === to) return [...ids];
  const next = [...ids];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

/** Moves `moving` as one block to `toId`'s slot: after it when `toId` is past the block's first
 * item, else before. */
export function moveBlock(
  ids: readonly string[],
  moving: readonly string[],
  toId: string,
): string[] {
  const set = new Set(moving);
  const block = ids.filter((id) => set.has(id));
  const to = ids.indexOf(toId);
  if (block.length === 0 || to < 0 || set.has(toId)) return [...ids];
  const after = to > ids.indexOf(block[0]);
  const rest = ids.filter((id) => !set.has(id));
  const at = rest.indexOf(toId) + (after ? 1 : 0);
  rest.splice(at, 0, ...block);
  return rest;
}

// Shared, not per list: a cross-list drop's target never saw the drag start, yet must honour Esc.
let dragCancelled = false;

const VERTICAL_IDS = ['list.moveUp', 'list.moveDown'] as const;
const HORIZONTAL_IDS = ['list.moveLeft', 'list.moveRight'] as const;

interface SortableReorderOptions {
  /** Sortable `draggable` selector for items. */
  draggable: string;
  handle?: string;
  filter?: string;
  direction?: 'horizontal' | 'vertical';
  /** Default true; false keeps the clone inside a portalled layer. */
  fallbackOnBody?: boolean;
  disabled?: () => boolean;
  /** Items must be focusable. */
  keyboard?: boolean;
  /** Move only when focus sits in this selector's element, for items nesting other focusable
   * rows. */
  keyboardHandle?: string;
  group?: string;
  itemId?: (el: HTMLElement) => string | null;
  onAdd?: (id: string, beforeId: string | null) => void;
  canDropOutside?: (id: string) => boolean;
  /** `grab*` is where the press landed; both points are client coordinates. */
  onDropOutside?: (id: string, drop: OutsideDrop) => void;
}

export interface OutsideDrop {
  clientX: number;
  clientY: number;
  grabX: number;
  grabY: number;
}

function isOutside(x: number, y: number): boolean {
  return x < 0 || y < 0 || x >= window.innerWidth || y >= window.innerHeight;
}

/** vue-draggable-plus in forceFallback mode on an id mirror: the library reverts its DOM move
 * only when a list is bound. */
export function useSortableReorder(
  container: Ref<HTMLElement | null>,
  ids: () => readonly string[],
  onMove: (fromId: string, toId: string) => void,
  options: SortableReorderOptions,
): {
  dragging: Readonly<Ref<boolean>>;
  outside: Readonly<Ref<boolean>>;
  draggedId: Readonly<Ref<string | null>>;
} {
  const rowIds = shallowRef<string[]>([]);
  watch(
    ids,
    (v) => {
      rowIds.value = [...v];
    },
    { immediate: true },
  );
  const dragging = shallowRef(false);
  const outside = shallowRef(false);
  let grab = { x: 0, y: 0, pointerId: 0 };
  let last = { x: 0, y: 0 };
  const canLeave = (id: string | null | undefined) =>
    !!id && !!options.onDropOutside && (options.canDropOutside?.(id) ?? true);
  const draggedId = shallowRef<string | null>(null);
  const tearing = () => canLeave(draggedId.value);
  const idOf = (el: HTMLElement) => options.itemId?.(el) ?? el.dataset.tabId ?? null;

  const sortable = useDraggable(
    container,
    rowIds,
    computed(() => ({
      // A portalled container is absent at mount.
      immediate: false,
      draggable: options.draggable,
      handle: options.handle,
      filter: options.filter,
      preventOnFilter: false,
      direction: options.direction,
      disabled: options.disabled?.() ?? false,
      group: options.group
        ? { name: options.group, pull: true, put: true }
        : { name: 'sortable-reorder', pull: false, put: false },
      forceFallback: true,
      fallbackOnBody: options.fallbackOnBody ?? true,
      fallbackTolerance: DRAG_TOLERANCE_PX,
      ghostClass: SORTABLE_GHOST_CLASS,
      onStart: (evt) => {
        dragging.value = true;
        dragCancelled = false;
        draggedId.value = idOf(evt.item);
        last = { x: grab.x, y: grab.y };
        // So a drag always ends once the pointer leaves the viewport.
        try {
          evt.item.setPointerCapture(grab.pointerId);
        } catch {
          // Pointer gone or uncapturable; the drag still ends.
        }
      },
      onEnd: (evt) => {
        const wasOutside = outside.value;
        dragging.value = false;
        outside.value = false;
        draggedId.value = null;
        // Sortable swallows the click after a drag; an outside release makes none, so spend it or
        // the next click is eaten.
        if (isOutside(last.x, last.y))
          document.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
        const id = idOf(evt.item);
        if (dragCancelled || !wasOutside || !id || !canLeave(id)) return;
        rowIds.value = [...ids()];
        options.onDropOutside?.(id, {
          clientX: last.x,
          clientY: last.y,
          grabX: grab.x,
          grabY: grab.y,
        });
      },
      // Put the id mirror and DOM back: the real order changes only when the backend snapshot
      // lands.
      onAdd: (evt) => {
        const id = options.itemId?.(evt.item);
        const beforeId = ids()[evt.newDraggableIndex ?? -1] ?? null;
        rowIds.value = [...ids()];
        if (!dragCancelled && id) options.onAdd?.(id, beforeId);
      },
      onRemove: () => {
        rowIds.value = [...ids()];
      },
      onUpdate: (evt) => {
        const current = ids();
        if (dragCancelled || outside.value) {
          rowIds.value = [...current];
          return;
        }
        const from = current[evt.oldDraggableIndex ?? -1];
        const to = current[evt.newDraggableIndex ?? -1];
        if (from && to && from !== to) onMove(from, to);
      },
    })),
  );

  useEventListener(container, 'pointerdown', (e: PointerEvent) => {
    grab = { x: e.clientX, y: e.clientY, pointerId: e.pointerId };
  });
  useEventListener(document, 'pointermove', (e: PointerEvent) => {
    if (!dragging.value) return;
    last = { x: e.clientX, y: e.clientY };
    outside.value = tearing() && isOutside(e.clientX, e.clientY);
  });
  // The release may land past the last move; its coordinates win.
  useEventListener(
    document,
    'pointerup',
    (e: PointerEvent) => {
      if (!dragging.value) return;
      last = { x: e.clientX, y: e.clientY };
      outside.value = tearing() && isOutside(e.clientX, e.clientY);
    },
    { capture: true },
  );

  useEventListener(document, 'keydown', (e: KeyboardEvent) => {
    if (dragging.value && e.key === 'Escape') dragCancelled = true;
  });

  if (options.keyboard) {
    const axisIds = options.direction === 'horizontal' ? HORIZONTAL_IDS : VERTICAL_IDS;
    useEventListener(container, 'keydown', (e: KeyboardEvent) => {
      if (e.isComposing || e.defaultPrevented || options.disabled?.()) return;
      const id = shortcutFor(e, axisIds);
      const el = (e.target as HTMLElement | null)?.closest<HTMLElement>(options.draggable);
      if (id === null || !el || !container.value?.contains(el)) return;
      if (options.keyboardHandle) {
        const handle = (e.target as HTMLElement).closest(options.keyboardHandle);
        if (!handle || !el.contains(handle)) return;
      }
      const items = [...container.value.querySelectorAll<HTMLElement>(options.draggable)];
      const current = ids();
      const from = current[items.indexOf(el)];
      const step = id === 'list.moveUp' || id === 'list.moveLeft' ? -1 : 1;
      const to = current[items.indexOf(el) + step];
      if (!from || !to) return;
      e.preventDefault();
      onMove(from, to);
      // A keyed row keeps its element across reorder but can lose focus; refocus the element that
      // held it.
      const focused = e.target as HTMLElement;
      void nextTick().then(() => {
        if (focused.isConnected) focused.focus();
      });
    });
  }

  watch(
    container,
    (el) => {
      if (el) sortable.start(el);
    },
    { immediate: true, flush: 'post' },
  );

  return { dragging, outside, draggedId };
}
