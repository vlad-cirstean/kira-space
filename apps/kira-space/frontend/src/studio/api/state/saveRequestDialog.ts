import type { GrpcSavedRequest, HttpSavedRequest } from '@shared/domain/collections';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';

// Own store, like every sibling dialog (useImportCurlStore, useCopyAsCurlStore, edit-raw, dynamic values).
// `submitSaveDialog` stays in useCollectionsStore, which owns the tree's load/reveal/cache machinery; it reads tabId/payload here and calls closeSaveDialog() on completion.

type SaveDialogPayload =
  | { protocol: 'http'; request: HttpSavedRequest }
  | { protocol: 'grpc'; request: GrpcSavedRequest };

interface SaveDialogState {
  open: boolean;
  /** The tab being saved. */
  tabId: string | null;
  suggestedName: string;
  payload: SaveDialogPayload | null;
}

export const useSaveRequestDialogStore = defineStore('saveRequestDialog', () => {
  // Settles at the next closeSaveDialog; a newer wait or open settles a pending one as dismissed.
  let pendingClose: ((saved: boolean) => void) | null = null;

  const state = reactive<SaveDialogState>({
    open: false,
    tabId: null,
    suggestedName: '',
    payload: null,
  });

  /** Save as… — the request view opens this without importing the dialog component. */
  function openSaveDialog(tabId: string, suggestedName: string, request: HttpSavedRequest): void {
    pendingClose?.(false);
    pendingClose = null;
    state.tabId = tabId;
    state.suggestedName = suggestedName;
    state.payload = { protocol: 'http', request };
    state.open = true;
  }

  /** openSaveDialog's own gRPC sibling. */
  function openSaveGrpcDialog(
    tabId: string,
    suggestedName: string,
    request: GrpcSavedRequest,
  ): void {
    pendingClose?.(false);
    pendingClose = null;
    state.tabId = tabId;
    state.suggestedName = suggestedName;
    state.payload = { protocol: 'grpc', request };
    state.open = true;
  }

  /** `saved` is true only when the dialog created and bound the row. */
  function closeSaveDialog(saved = false): void {
    state.open = false;
    state.payload = null;
    state.tabId = null;
    pendingClose?.(saved);
    pendingClose = null;
  }

  /** Resolves true once the open dialog saved, false when it was dismissed. */
  function waitForClose(): Promise<boolean> {
    pendingClose?.(false);
    return new Promise((resolve) => {
      pendingClose = resolve;
    });
  }

  return {
    ...toRefs(state),
    openSaveDialog,
    openSaveGrpcDialog,
    closeSaveDialog,
    waitForClose,
  };
});
