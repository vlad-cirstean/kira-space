import { mergeRawHeaders, parseRawRequest, type RawWarning } from '@kira/api-core';
import type { HttpBodyMode } from '@shared/domain/http';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { findHttpRequestTab, patchHttpRequestTabState } from '../tabs';

// The raw editor's state, mirroring http/state/curl.ts's importCurlDialogState (one `open` flag plus what the dialog needs to seed and Apply). The text is not stored here: only EditRawRequestDialog.vue reads it, so it stays a local ref seeded from `initialText`.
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
  /** Set when the parsed body's mode differs from the tab's mode before this edit, most commonly `urlencoded` folding into `raw` (raw HTTP has no `urlencoded` form) or any Content-Type edit that moves the body between table rows. Bytes and headers sent are unaffected; only which editor renders them changes. */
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

  /** Pure and synchronous. EditRawRequestDialog.vue debounces its calls (400ms, as ImportCurlDialog.vue over previewCurl below) instead of calling from `@update:doc`, since the raw buffer is the full generated request, not short hand-typed text. */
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

  /** Apply patches the current tab, never a fresh one (unlike submitImportCurl), since this re-authors the current request. After it the tab is ordinary and send() runs its usual two-stage resolution over any `{{name}}` references the edited text carries (the point of parsing back into the model, not sending the buffer verbatim).
   * Returns false (dialog stays open) only for a parse error the Apply button should already have disabled against. */
  function applyEditRaw(text: string): boolean {
    const result = parseRawRequest(text, state.originalUrl);
    if ('error' in result) return false;
    // The editor shows only enabled, named rows; merge keeps the disabled/blank rows and descriptions.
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
