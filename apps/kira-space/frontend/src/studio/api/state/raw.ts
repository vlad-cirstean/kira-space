import { mergeRawHeaders, parseRawRequest, type RawWarning } from '@kira/api-core';
import type { HttpBodyMode } from '@shared/domain/http';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { findHttpRequestTab, patchHttpRequestTabState } from '../tabs';

// The raw editor's state, mirroring importCurlDialogState. The text stays a local ref in
// EditRawRequestDialog.vue, which alone reads it.
interface EditRawDialogState {
  open: boolean;
  tabId: string;
  initialText: string;
  originalBodyMode: HttpBodyMode;
  originalUrl: string;
}

export interface RawPreview {
  error: string | null;
  warnings: RawWarning[];
  /**
   * Set when the parsed body's mode differs from the tab's, e.g. `urlencoded` folding into `raw`.
   * Only the editor changes.
   */
  modeChanged: { from: HttpBodyMode; to: HttpBodyMode } | null;
}

export const useEditRawStore = defineStore('editRaw', () => {
  const state = reactive<EditRawDialogState>({
    open: false,
    tabId: '',
    initialText: '',
    originalBodyMode: 'none',
    originalUrl: '',
  });

  function openEditRawDialog(
    tabId: string,
    initialText: string,
    originalBodyMode: HttpBodyMode,
    originalUrl: string,
  ): void {
    state.open = true;
    state.tabId = tabId;
    state.initialText = initialText;
    state.originalBodyMode = originalBodyMode;
    state.originalUrl = originalUrl;
  }

  function closeEditRawDialog(): void {
    state.open = false;
  }

  /**
   * Pure and synchronous. EditRawRequestDialog.vue debounces its calls (400ms) rather than calling
   * from `@update:doc`: the buffer is the full generated request.
   */
  function previewRaw(text: string): RawPreview {
    const result = parseRawRequest(text, state.originalUrl);
    if ('error' in result) {
      return { error: result.error, warnings: [], modeChanged: null };
    }
    const modeChanged =
      result.state.bodyMode !== state.originalBodyMode
        ? { from: state.originalBodyMode, to: result.state.bodyMode }
        : null;
    return { error: null, warnings: result.warnings, modeChanged };
  }

  /**
   * Apply patches the current tab, never a fresh one: it re-authors this request. False keeps the
   * dialog open, only for a parse error.
   */
  function applyEditRaw(text: string): boolean {
    const result = parseRawRequest(text, state.originalUrl);
    if ('error' in result) return false;
    // The editor shows only enabled, named rows; merge keeps the disabled/blank rows and
    // descriptions.
    const current = findHttpRequestTab(state.tabId)?.state.headers ?? [];
    patchHttpRequestTabState(state.tabId, {
      ...result.state,
      headers: mergeRawHeaders(current, result.state.headers),
    });
    closeEditRawDialog();
    return true;
  }

  return { ...toRefs(state), openEditRawDialog, closeEditRawDialog, previewRaw, applyEditRaw };
});
