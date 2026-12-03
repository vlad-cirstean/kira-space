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
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { openApiRequestTab, patchHttpRequestTabState } from '../tabs';
import { loadVariableRows } from './apiQueries';
import { createRevealExpiry } from './revealExpiry';
import { useVariableSetStore } from './variables';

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

/** A URL that still carries an unresolved `{{var}}` fails `new URL()` — this is a live preview
 *  over untrusted pasted text, so the summary falls back to the raw string rather than throwing. */
function urlSummary(url: string): string {
  if (url === '') return t('studio.api.curl.summary.noUrl.label');
  try {
    const u = new URL(url);
    return `${u.host}${u.pathname}`;
  } catch {
    return url;
  }
}

/** The live one-line summary — "POST · api.example.com/v1/orders · 3 headers · JSON body". */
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

// Import-from-curl dialog store, as http/state/dynamicValues.ts (one `open` flag, nothing tab-scoped); the pasted text stays a local ref in ImportCurlDialog.vue since nothing else reads it.
export const useImportCurlStore = defineStore('importCurl', () => {
  const state = reactive({ open: false });

  function openImportCurlDialog(): void {
    state.open = true;
  }

  function closeImportCurlDialog(): void {
    state.open = false;
  }

  /** parseCurl is pure and synchronous but not cheap enough to call unthrottled per keystroke: ImportCurlDialog.vue debounces its calls (400ms). An empty paste is neither error nor preview. */
  function previewCurl(text: string): CurlPreview {
    if (text.trim() === '') return { summary: '', warnings: [], error: null };
    const parsed = parseCurl(text);
    if ('error' in parsed) return { summary: '', warnings: [], error: parsed.error };
    return { summary: summarizeParsed(parsed.state), warnings: parsed.warnings, error: null };
  }

  /** Opens a fresh 'http-request' tab and patches it, never the tab the user may be editing. Returns false (dialog stays open) only for a parse error the Import button should already have disabled against. */
  function submitImportCurl(text: string): boolean {
    const parsed = parseCurl(text);
    if ('error' in parsed) return false;
    const id = openApiRequestTab();
    patchHttpRequestTabState(id, parsed.state);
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

/** The paste path's sibling to submitImportCurl: same parser, but it patches the tab the user pasted into (an explicit gesture at the URL bar). Returns false on a parse error, which the caller treats as "not curl" and lets the paste proceed, so a string passing looksLikeCurlCommand that parseCurl rejects is never swallowed; a plain function, no state. */
export function applyCurlToTab(tabId: string, text: string): boolean {
  const parsed = parseCurl(text);
  if ('error' in parsed) return false;
  patchHttpRequestTabState(tabId, parsed.state);
  return true;
}

// ---- Copy as curl: masked by default, one gated reveal, nothing persisted ----
// The caller (HttpRequestView.vue) computes the frozen resolution as send() does (views/httprequest/state.ts resolveForExport) and hands the plain result to openCopyAsCurlDialog; this module never reaches into views/** (views/ may import http/, not the reverse). A separate store from the import dialog: no shared state.

interface CopyAsCurlDialogState {
  open: boolean;
  method: string;
  resolved: ResolvedRequest | null;
  defaultContentType: string;
  collectionId: string;
  environmentId: string;
  /** Every distinct secret name stage 1 deferred, in first-encountered order. */
  deferredNames: string[];
  /** A second transient map with `revealedValues`' identical discipline — dropped
   *  on close, keyed by *name* here (not variable id) since that is what a `{{name}}` span carries. */
  revealedSecretValues: Record<string, string>;
  /** A reveal failure's message — this dialog's own sink, never `variablesDialogState.error`. */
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

  // Expired entries must drop from the revealed-secret map, not only on open/close: currentCurlCommand() renders the real secret, and the dialog can sit open past the 5-minute localauth grace that authorised the reveal. Dropping an expired entry re-masks the command (pure over this reactive map).
  const revealedSecretValuesExpiry = createRevealExpiry(state.revealedSecretValues);

  // Bumped on open and close: a reveal loop from a superseded dialog stops and writes nothing.
  let openSeq = 0;

  function dropRevealed(): void {
    for (const key of Object.keys(state.revealedSecretValues)) {
      delete state.revealedSecretValues[key];
    }
    revealedSecretValuesExpiry.clearAll();
  }

  /** Re-masks the command; the shared reveal map goes too, so a later Show runs the gate again. */
  function hideSecretValues(): void {
    openSeq++;
    dropRevealed();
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
    dropRevealed();
  }

  function closeCopyAsCurlDialog(): void {
    openSeq++;
    state.open = false;
    state.resolved = null;
    // Nothing generated is ever persisted — dropped on close, the same discipline
    // `revealedValues` follows.
    dropRevealed();
    // revealSecretValues calls the shared revealVariable (state/variables.ts), which writes variables.ts's `revealedValues`, not this dialog's `revealedSecretValues`; closing only the latter left a stale entry that VariablesDialog.vue's "already revealed" check trusted with no re-auth prompt.
    useVariableSetStore().clearRevealed();
  }

  /** The command for the current reveal state: masked (deferred spans stay literal `{{name}}`) until revealSecretValues() fills some or all. Pure over the store's reactive fields, so a dialog `computed()` re-renders when one changes. */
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

  /** Precedence over the id a deferred name belongs to: environment wins over collection, as mergeVariableRows (./variables.ts). async because loadVariableRows is cache-first, awaiting a fetch only when a broadcast invalidated the cache since the dialog opened. */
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

  /** One `revealVariable` call per deferred name (four outcomes, `confirmDialog` fallback, 5-minute grace). A cancelled, declined or errored reveal leaves the name out of `revealedSecretValues`, so its `{{name}}` span stays literal and nothing throws. */
  async function revealSecretValues(): Promise<void> {
    const { deferredNames, collectionId, environmentId } = state;
    const mySeq = openSeq;
    state.error = null;
    for (const name of deferredNames) {
      if (state.revealedSecretValues[name] !== undefined) continue;
      const id = await findSecretVariableId(name, collectionId, environmentId);
      if (mySeq !== openSeq) return;
      if (!id) continue;
      // Branch on this call's own return value, not on the shared revealedValues map: a stale
      // success there for the same id must not mask a cancelled/unavailable/errored outcome.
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

  /** Copy is available in both states — the masked form is a legal, useful, non-runnable
   *  command; the revealed form requires having passed the gate above first. */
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
