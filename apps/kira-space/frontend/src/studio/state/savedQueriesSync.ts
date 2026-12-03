import { queryClient } from '@workbench/state/queryClient';
import { control } from '../bridge/control';

// Saved-query menus stay fresh until invalidated, so writes announce: Go emits
// kira:savedQueries:changed per write and kira:filterHistory:changed per recorded filter, from any
// window.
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
