// CommitGrid.vue's key handler, moved out with its inputs passed in explicitly. The nav keys' shared `length === 0`
// guard is hoisted above their switch.
import type { RowPlan } from '@kira/git-core';
import type { Ref } from 'vue';

const NAV_KEYS = new Set(['ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown']);

export interface GridKeyboardDeps {
  plan: () => RowPlan;
  /** CommitGrid.vue's own `focusedRowIndex` — a plain (non-reactive) module-scope `let`, so this
   *  must be a getter, read fresh on every call, not a value snapshotted once. */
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

// One of the six nav keys — `undefined` when `event.key` isn't one of them at all (the caller's
// own signal to fall through to handleActionKey), `false`/`true` otherwise.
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
  return undefined; // unreachable — NAV_KEYS.has(event.key) above already matched one of the six.
}

// Every non-nav key handleGridKeyDown claims: Enter/Space (group toggling), Escape/F5
// (detail pane and refresh), F10/ContextMenu (the row's own context menu).
function handleActionKey(
  event: KeyboardEvent,
  deps: GridKeyboardDeps,
  currentDisplayRow: number,
  currentStoreRow: number,
): boolean {
  switch (event.key) {
    case 'Enter':
      event.preventDefault();
      // Enter on a focused placeholder expands it instead of toggling the detail pane (no commit to show).
      if (currentDisplayRow >= 0 && deps.plan().entryAt(currentDisplayRow).kind === 'collapsed') {
        deps.toggleGroup(currentDisplayRow);
      } else {
        deps.emit('toggleDetail');
      }
      return true;
    case ' ':
      // Space is claimed only for a focused placeholder, so an ordinary row's Space falls through to the browser
      // default (page-down scroll).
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

/** Keyboard model moved out of CommitGrid.vue; the boolean return matters for `Tab` (see its onKeyDown subscription). */
export function handleGridKeyDown(event: KeyboardEvent, deps: GridKeyboardDeps): boolean {
  const length = deps.plan().length;
  const currentStoreRow = deps.selectionRow.value;
  const selectionDisplayRow = currentStoreRow < 0 ? -1 : deps.plan().displayRowOf(currentStoreRow);
  // Navigation continues from the focused DOM row, not the last selected commit: a collapsed placeholder is focusable
  // but never selected, so `selection.row` alone would strand navigation. Falls back to the selection-derived row
  // before any `focusin`.
  const focused = deps.focusedRowIndex();
  const currentDisplayRow = focused !== null && focused < length ? focused : selectionDisplayRow;

  const navResult = handleNavKey(event, deps, length, currentDisplayRow);
  if (navResult !== undefined) return navResult;
  return handleActionKey(event, deps, currentDisplayRow, currentStoreRow);
}
