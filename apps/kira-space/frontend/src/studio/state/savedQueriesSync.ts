import { queryClient } from '@workbench/state/queryClient';
import { control } from '../bridge/control';

// Saved-query menus read once and stay fresh until invalidated, so a write announces itself: Go emits kira:savedQueries:changed after each write and kira:filterHistory:changed after each recorded filter, from any window.
// The kind prefixes mirror each menu's key.
let unsubscribeSaved: (() => void) | null = null;
let unsubscribeHistory: (() => void) | null = null;

export function initSavedQueriesSync(): void {
  unsubscribeSaved?.();
  unsubscribeSaved = control.onSavedQueriesChanged(({ connectionId }) => {
    void queryClient.invalidateQueries({ queryKey: ['filterHistory', connectionId] });
    void queryClient.invalidateQueries({ queryKey: ['consoleSaved', connectionId] });
  });
  unsubscribeHistory?.();
  unsubscribeHistory = control.onFilterHistoryChanged(({ connectionId, path }) => {
    void queryClient.invalidateQueries({ queryKey: ['filterHistory', connectionId, path] });
  });
}
