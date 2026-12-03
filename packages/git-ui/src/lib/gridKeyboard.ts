// CommitGrid.vue's key handler, moved out with inputs passed in. The nav keys' shared `length ===
// 0` guard sits above their switch.
import type { RowPlan } from '@kira/git-core';
import type { Ref } from 'vue';

const NAV_KEYS = new Set(['ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown']);

export interface GridKeyboardDeps {
  plan: () => RowPlan;
  /** CommitGrid.vue's `focusedRowIndex` is a non-reactive module-scope `let`: read it fresh via
   * this getter. */
  focusedRowIndex: () => number | null;
  selectionRow: Ref<number>;
  moveSelection: (displayRow: number) => void;
  pageSize: () => number;
  toggleGroup: (displayRow: number) => void;
  openMenuFromKeyboard: (row: number) => void;
  emit: {
    (e: 'toggleDetail'): void;
    (e: 'closeDetail'): void;
    (e: 'refresh'): void;
  };
}

// One of the six nav keys; `undefined` when `event.key` is none of them (falls through to
// handleActionKey), else `false`/`true`.
function handleNavKey(
  event: KeyboardEvent,
  deps: GridKeyboardDeps,
  length: number,
  currentDisplayRow: number,
): boolean | undefined {
  if (!NAV_KEYS.has(event.key)) return undefined;
  if (length === 0) return false;
  event.preventDefault();
  switch (event.key) {
    case 'ArrowUp':
      deps.moveSelection(currentDisplayRow < 0 ? 0 : currentDisplayRow - 1);
      return true;
    case 'ArrowDown':
      deps.moveSelection(currentDisplayRow < 0 ? 0 : currentDisplayRow + 1);
      return true;
    case 'Home':
      deps.moveSelection(0);
      return true;
    case 'End':
      deps.moveSelection(length - 1);
      return true;
    case 'PageUp':
      deps.moveSelection(Math.max(currentDisplayRow, 0) - deps.pageSize());
      return true;
    case 'PageDown':
      deps.moveSelection(Math.max(currentDisplayRow, 0) + deps.pageSize());
      return true;
  }
  return undefined;
}

// Non-nav keys claimed: Enter/Space (group toggle), Escape/F5 (detail pane, refresh),
// F10/ContextMenu (row menu).
function handleActionKey(
  event: KeyboardEvent,
  deps: GridKeyboardDeps,
  currentDisplayRow: number,
  currentStoreRow: number,
): boolean {
  switch (event.key) {
    case 'Enter':
      event.preventDefault();
      // Enter on a focused placeholder expands it, since it has no commit to show.
      if (currentDisplayRow >= 0 && deps.plan().entryAt(currentDisplayRow).kind === 'collapsed') {
        deps.toggleGroup(currentDisplayRow);
      } else {
        deps.emit('toggleDetail');
      }
      return true;
    case ' ':
      // Space is claimed only for a focused placeholder; an ordinary row's Space scrolls the page.
      if (currentDisplayRow < 0 || deps.plan().entryAt(currentDisplayRow).kind !== 'collapsed') {
        return false;
      }
      event.preventDefault();
      deps.toggleGroup(currentDisplayRow);
      return true;
    case 'Escape':
      event.preventDefault();
      deps.emit('closeDetail');
      return true;
    case 'F5':
      event.preventDefault();
      deps.emit('refresh');
      return true;
    case 'F10':
      if (!event.shiftKey || currentStoreRow < 0) return false;
      event.preventDefault();
      deps.openMenuFromKeyboard(currentStoreRow);
      return true;
    case 'ContextMenu':
      if (currentStoreRow < 0) return false;
      event.preventDefault();
      deps.openMenuFromKeyboard(currentStoreRow);
      return true;
    default:
      return false;
  }
}

export function handleGridKeyDown(event: KeyboardEvent, deps: GridKeyboardDeps): boolean {
  const length = deps.plan().length;
  const currentStoreRow = deps.selectionRow.value;
  const selectionDisplayRow = currentStoreRow < 0 ? -1 : deps.plan().displayRowOf(currentStoreRow);
  // Navigate from the focused DOM row: a collapsed placeholder is focusable but never selected.
  // Before any `focusin`, use the selection row.
  const focused = deps.focusedRowIndex();
  const currentDisplayRow = focused !== null && focused < length ? focused : selectionDisplayRow;

  const navResult = handleNavKey(event, deps, length, currentDisplayRow);
  if (navResult !== undefined) return navResult;
  return handleActionKey(event, deps, currentDisplayRow, currentStoreRow);
}
