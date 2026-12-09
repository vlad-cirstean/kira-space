import {
  applySecretValues,
  type CurlWarning,
  type ParsedCurl,
  parseCurl,
  type ResolvedRequest,
  toCurl,
} from '@kira/api-core';
import type { HttpCodeLanguage } from '@shared/domain/http';
import { t } from '@theme/i18n';
import { copyOrReportError } from '@workbench/behaviour/clipboard';
import { loadVariableRows } from '@workbench/environments/queries';
import { createRevealExpiry } from '@workbench/environments/revealExpiry';
import { useVariableSetStore } from '@workbench/environments/variableSet';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { openApiRequestTab, patchHttpRequestTabState } from '../tabs';

const CODE_LABEL: Readonly<Record<HttpCodeLanguage, string>> = {
  javascript: 'JavaScript',
  json: 'JSON',
  html: 'HTML',
  xml: 'XML',
};

function bodySummary(state: ParsedCurl['state']): string | null {
  switch (state.bodyMode) {
    case 'none':
      return null;
    case 'raw':
      return t('studio.api.curl.summary.rawBody.label');
    case 'code':
      return t('studio.api.curl.summary.codeBody.label', {
        language: CODE_LABEL[state.codeLanguage],
      });
    case 'urlencoded':
      return t('studio.api.curl.summary.formBody.label');
    case 'formdata':
      return t('studio.api.curl.summary.multipartBody.label');
    case 'file':
      return t('studio.api.curl.summary.binaryBody.label');
  }
}

/**
 * A URL with an unresolved `{{var}}` fails `new URL()`: this is a live preview over pasted text, so
 * fall back to the raw string.
 */
function urlSummary(url: string): string {
  if (url === '') return t('studio.api.curl.summary.noUrl.label');
  try {
    const u = new URL(url);
    return `${u.host}${u.pathname}`;
  } catch {
    return url;
  }
}

/** Live one-line summary, e.g. "POST · api.example.com/v1/orders · 3 headers · JSON body". */
function summarizeParsed(state: ParsedCurl['state']): string {
  const parts = [state.method, urlSummary(state.url)];
  if (state.headers.length > 0) {
    parts.push(t('studio.api.curl.summary.headers.label', { count: state.headers.length }));
  }
  const body = bodySummary(state);
  if (body) parts.push(body);
  return parts.join(' · ');
}

export interface CurlPreview {
  summary: string;
  warnings: CurlWarning[];
  error: string | null;
}

/**
 * Opens a fresh 'http-request' tab filled from the curl text, never an existing one. Returns false
 * only on a parse error.
 */
export function openCurlRequestTab(text: string): boolean {
  const parsed = parseCurl(text);
  if ('error' in parsed) return false;
  patchHttpRequestTabState(openApiRequestTab(), parsed.state);
  return true;
}

// Import-from-curl dialog store: one `open` flag and a one-shot `seed`; the pasted text stays a
// local ref in ImportCurlDialog.vue, which takes the seed when it opens.
export const useImportCurlStore = defineStore('importCurl', () => {
  const state = reactive({ open: false, seed: '' });

  function openImportCurlDialog(text = ''): void {
    state.seed = text;
    state.open = true;
  }

  function closeImportCurlDialog(): void {
    state.open = false;
  }

  /**
   * parseCurl is too costly to run per keystroke: ImportCurlDialog.vue debounces (400ms). An empty
   * paste is neither error nor preview.
   */
  function previewCurl(text: string): CurlPreview {
    if (text.trim() === '') return { summary: '', warnings: [], error: null };
    const parsed = parseCurl(text);
    if ('error' in parsed) return { summary: '', warnings: [], error: parsed.error };
    return { summary: summarizeParsed(parsed.state), warnings: parsed.warnings, error: null };
  }

  /** Returns false (dialog stays open) only on a parse error. */
  function submitImportCurl(text: string): boolean {
    if (!openCurlRequestTab(text)) return false;
    closeImportCurlDialog();
    return true;
  }

  return {
    ...toRefs(state),
    openImportCurlDialog,
    closeImportCurlDialog,
    previewCurl,
    submitImportCurl,
  };
});

/**
 * Paste-path sibling of submitImportCurl: patches the tab pasted into. Returns false on a parse
 * error, so the paste proceeds.
 */
export function applyCurlToTab(tabId: string, text: string): boolean {
  const parsed = parseCurl(text);
  if ('error' in parsed) return false;
  patchHttpRequestTabState(tabId, parsed.state);
  return true;
}

// Copy as curl: masked by default, one gated reveal, nothing persisted. Caller passes the frozen
// resolution; this module never imports views/**.

interface CopyAsCurlDialogState {
  open: boolean;
  method: string;
  resolved: ResolvedRequest | null;
  defaultContentType: string;
  collectionId: string;
  environmentId: string;
  /** Every distinct secret name stage 1 deferred, in first-encountered order. */
  deferredNames: string[];
  /**
   * Transient map with `revealedValues`' discipline (dropped on close), keyed by name since a
   * `{{name}}` span carries that.
   */
  revealedSecretValues: Record<string, string>;
  /** A reveal failure's message; never `variablesDialogState.error`. */
  error: string | null;
}

export const useCopyAsCurlStore = defineStore('copyAsCurl', () => {
  const state = reactive<CopyAsCurlDialogState>({
    open: false,
    method: 'GET',
    resolved: null,
    defaultContentType: '',
    collectionId: '',
    environmentId: '',
    deferredNames: [],
    revealedSecretValues: {},
    error: null,
  });

  // Expired entries must drop from the revealed map: the dialog can outlive the 5-minute reveal
  // grace. Dropping re-masks the command.
  const revealedSecretValuesExpiry = createRevealExpiry(state.revealedSecretValues);

  // Bumped on open and close: a reveal loop from a superseded dialog stops and writes nothing.
  let openSeq = 0;

  /** Re-masks the command; the shared reveal map goes too, so a later Show runs the gate again. */
  function hideSecretValues(): void {
    openSeq++;
    revealedSecretValuesExpiry.clearAll();
    useVariableSetStore().clearRevealed();
  }

  function openCopyAsCurlDialog(
    method: string,
    resolved: ResolvedRequest,
    deferredNames: readonly string[],
    defaultContentType: string,
    collectionId: string,
    environmentId: string,
  ): void {
    openSeq++;
    state.open = true;
    state.method = method;
    state.resolved = resolved;
    state.defaultContentType = defaultContentType;
    state.collectionId = collectionId;
    state.environmentId = environmentId;
    state.deferredNames = [...deferredNames];
    state.error = null;
    revealedSecretValuesExpiry.clearAll();
  }

  function closeCopyAsCurlDialog(): void {
    openSeq++;
    state.open = false;
    state.resolved = null;
    // Nothing generated is persisted: dropped on close, as `revealedValues` is.
    revealedSecretValuesExpiry.clearAll();
    // revealSecretValues writes the variable set store's `revealedValues`, not
    // `revealedSecretValues`: closing only the latter left an entry the file editor trusted with no
    // re-auth.
    useVariableSetStore().clearRevealed();
  }

  /**
   * The command for the current reveal state: masked (deferred spans stay `{{name}}`) until
   * revealSecretValues() fills some. Pure over reactive fields, so `computed()` re-renders.
   */
  function currentCurlCommand(): string {
    const { resolved, method, defaultContentType, revealedSecretValues } = state;
    if (!resolved) return '';
    const hasRevealed = Object.keys(revealedSecretValues).length > 0;
    const effective = hasRevealed ? applySecretValues(resolved, revealedSecretValues) : resolved;
    return toCurl({
      method,
      url: effective.url,
      headers: effective.headers,
      body: effective.body,
      defaultContentType,
    });
  }

  /**
   * Environment wins over collection, as the effective variables do. async because loadVariableRows
   * is cache-first, fetching only after an invalidating broadcast.
   */
  async function findSecretVariableId(
    name: string,
    collectionId: string,
    environmentId: string,
  ): Promise<string | null> {
    const envRows = await loadVariableRows('environment', environmentId);
    const env = envRows.find((v) => v.isSecret && v.name === name);
    if (env) return env.id;
    const colRows = await loadVariableRows('collection', collectionId);
    const col = colRows.find((v) => v.isSecret && v.name === name);
    return col?.id ?? null;
  }

  /**
   * One `revealVariable` call per deferred name. A cancelled, declined or errored reveal leaves the
   * name out, so its `{{name}}` stays literal.
   */
  async function revealSecretValues(): Promise<void> {
    const { deferredNames, collectionId, environmentId } = state;
    const mySeq = openSeq;
    state.error = null;
    for (const name of deferredNames) {
      if (state.revealedSecretValues[name] !== undefined) continue;
      const id = await findSecretVariableId(name, collectionId, environmentId);
      if (mySeq !== openSeq) return;
      if (!id) continue;
      // Branch on this call's own return, not the shared revealedValues: a stale success for the
      // same id must not mask a failed outcome.
      const value = await useVariableSetStore().revealVariable(id, (message) => {
        if (mySeq === openSeq) state.error = message;
      });
      if (mySeq !== openSeq) {
        useVariableSetStore().clearRevealed();
        return;
      }
      if (value !== undefined) {
        state.revealedSecretValues[name] = value;
        revealedSecretValuesExpiry.schedule(name);
      }
    }
  }

  /**
   * Copy works in both states: the masked form is a legal non-runnable command; the revealed form
   * passed the gate.
   */
  function copyCurlCommand(): void {
    void copyOrReportError(currentCurlCommand(), (message) => {
      state.error = message;
    });
  }

  return {
    ...toRefs(state),
    openCopyAsCurlDialog,
    closeCopyAsCurlDialog,
    currentCurlCommand,
    revealSecretValues,
    hideSecretValues,
    copyCurlCommand,
  };
});
