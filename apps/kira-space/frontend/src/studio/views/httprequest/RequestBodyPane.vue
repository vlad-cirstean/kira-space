<script setup lang="ts">
import {
  BODY_MODE_OPTIONS,
  CODE_LANGUAGE_OPTIONS,
  contentTypeCaption,
  editorLanguageForCode,
  type HttpBodySelection,
  userContentTypeHeader,
} from '@kira/api-core';
import type { HttpCodeLanguage } from '@shared/domain/http';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { NativeSelect } from '@theme/components/ui/native-select';
import { type MessageKey, t } from '@theme/i18n';
import { useKeptEditorScroll } from '@workbench/behaviour/viewState';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import type { RangeHighlight } from '@workbench/editor/ranges';
import { tabViewKey } from '@workbench/state/viewState';
import { computed, ref } from 'vue';
import type { HttpRequestTabRecord } from '../../../state/tabDomain';
import {
  type VariableSupport,
  variableCompletionSource,
  variableHoverSource,
} from '../../api/state/variableCompletion';
import { patchHttpRequestTabState } from '../../api/tabs';
import MonacoHost from '../../editor/MonacoHost.vue';
import { INLINE_CHARS } from '../../workers/parse/client';
import { useParseWorker } from '../../workers/parse/useParseWorker';
import { beautifyFor, canBeautify } from '../shared/celleditor/formats';
import { reasonText } from '../shared/reasonText';
import BinaryBodyPicker from './BinaryBodyPicker.vue';
import FormDataTable from './FormDataTable.vue';
import UrlEncodedTable from './UrlEncodedTable.vue';

// Mode selector, code-language select, auto-Content-Type caption and per-mode editor host. `raw` is a plain-text buffer; `code` offers four syntax-highlighted languages.
const props = defineProps<{
  tab: HttpRequestTabRecord;
  /** HttpRequestView.vue's variableSupport(...): rangeHighlights colours both editable hosts (raw and code/JSON) with `{{variable}}` references like the URL/header fields;
   * the rest is forwarded to the urlencoded/form-data value cells. */
  variables?: VariableSupport;
  /** HttpRequestView.vue's #toolbar-2 filter box, forwarded to the row-table body modes (urlencoded, form-data); a no-op for raw/code/binary. */
  filterQuery?: string;
  /** HttpRequestView.vue's persisted description-column toggle, forwarded the same way. */
  showDescriptions?: boolean;
  /** The hoisted find bar's ranges for whichever text editor is showing. This pane's `rangeHighlights` compartment is taken by the {{variable}} colouring,
   * so the two sources are merged below rather than one replacing the other. */
  findHighlights?: (doc: string) => readonly RangeHighlight[];
}>();

const bodyScroll = useKeptEditorScroll(() =>
  tabViewKey(props.tab.id, `body:${props.tab.state.bodyMode}`),
);

/** Variable ranges first, find ranges second: a match's class wins on overlap, as a user searching text inside a {{reference}} expects. rangeHighlightPlugin sorts and validates its input.
 * Identity changes whenever either source does, which makes MonacoHost's watch repaint. */
const bodyHighlights = computed<((doc: string) => readonly RangeHighlight[]) | undefined>(() => {
  const vars = props.variables?.rangeHighlights;
  const find = props.findHighlights;
  if (!find) return vars;
  if (!vars) return find;
  return (doc: string) => [...vars(doc), ...find(doc)];
});

/** The editable text buffers in the order the find bar numbers them; exactly one is mounted, so the list has one element or none. */
const findableDoc = computed<string | null>(() => {
  if (props.tab.state.bodyMode === 'raw') return props.tab.state.body;
  if (props.tab.state.bodyMode === 'code') return props.tab.state.code;
  return null;
});
// The mounted editor host, so the find bar can scroll a match into view; whichever of the two refs is non-null is live.
const rawHostRef = ref<{ scrollRangeIntoView(from: number, to: number): void } | null>(null);
const codeHostRef = ref<{ scrollRangeIntoView(from: number, to: number): void } | null>(null);
const findHost = computed(() => rawHostRef.value ?? codeHostRef.value);
defineExpose({ findableDoc, findHost });

// JSON is a UI-level segment over the same `bodyMode`/`codeLanguage` storage: no schema, wire or Go change.
const selection = computed<HttpBodySelection>(() =>
  props.tab.state.bodyMode === 'code' && props.tab.state.codeLanguage === 'json'
    ? 'json'
    : props.tab.state.bodyMode,
);

function setSelection(next: HttpBodySelection): void {
  if (next === 'json') {
    patchHttpRequestTabState(props.tab.id, { bodyMode: 'code', codeLanguage: 'json' });
    return;
  }
  if (next === 'code' && props.tab.state.codeLanguage === 'json') {
    // Otherwise `selection` would snap back to 'json' and this segment would be unclickable: Code always means a non-JSON language.
    patchHttpRequestTabState(props.tab.id, { bodyMode: 'code', codeLanguage: 'javascript' });
    return;
  }
  patchHttpRequestTabState(props.tab.id, { bodyMode: next });
}

function onCodeLanguageChange(value: unknown): void {
  const codeLanguage = String(value) as HttpCodeLanguage;
  patchHttpRequestTabState(props.tab.id, { codeLanguage });
  beautifyError.value = null;
}

function onRawChange(text: string): void {
  patchHttpRequestTabState(props.tab.id, { body: text });
}

function onCodeChange(text: string): void {
  patchHttpRequestTabState(props.tab.id, { code: text });
  beautifyError.value = null;
}

// Beautify is offered exactly where formats.ts's canBeautify says a lossless reformatter exists (json/xml).
const beautifyFormat = computed<'json' | 'xml' | null>(() => {
  const lang = props.tab.state.codeLanguage;
  if (lang !== 'json' && lang !== 'xml') return null;
  return canBeautify(lang) ? lang : null;
});

const parse = useParseWorker();
const beautifyError = ref<string | null>(null);
async function onBeautifyBody(): Promise<void> {
  const fmt = beautifyFormat.value;
  if (!fmt) return;
  const source = props.tab.state.code;
  const result =
    source.length <= INLINE_CHARS
      ? beautifyFor(fmt, source, 'indented')
      : await parse.run(`${fmt}.beautify`, { text: source, mode: 'indented' }).catch(() => null);
  if (!result) return; // the view unmounted mid-run
  // The buffer moved on while the worker ran: the result describes older text.
  if (props.tab.state.code !== source) return;
  if (result.ok) {
    patchHttpRequestTabState(props.tab.id, { code: result.text });
    beautifyError.value = null;
  } else {
    beautifyError.value = result.reason
      ? reasonText(result.reason)
      : t('studio.http.body.beautifyFailed.error');
  }
}

const editorLanguage = computed(() => editorLanguageForCode(props.tab.state.codeLanguage));

// States what the Content-Type precedence will do without injecting a synthetic row into state.headers (instead of Postman's greyed "hidden headers" list).
const caption = computed(() =>
  contentTypeCaption(
    props.tab.state.bodyMode,
    props.tab.state.codeLanguage,
    userContentTypeHeader(props.tab.state.headers),
  ),
);

const BODY_MODE_LABEL = {
  none: 'common.state.none.option',
  formdata: 'studio.http.bodyMode.formdata.label',
  urlencoded: 'studio.http.bodyMode.urlencoded.label',
  raw: 'common.raw.label',
  json: 'common.copyFormat.json.label',
  code: 'common.code.label',
  file: 'studio.http.bodyMode.file.label',
} as const satisfies Record<HttpBodySelection, MessageKey>;
const BODY_MODE_TOOLTIP = {
  none: 'studio.http.bodyMode.none.tooltip',
  formdata: 'studio.http.bodyMode.formdata.tooltip',
  urlencoded: 'studio.http.bodyMode.urlencoded.tooltip',
  raw: 'common.plainText.label',
  json: 'studio.http.bodyMode.json.tooltip',
  code: 'studio.http.bodyMode.code.tooltip',
  file: 'studio.http.bodyMode.file.tooltip',
} as const satisfies Record<HttpBodySelection, MessageKey>;
const BODY_MODE_ITEMS = computed(() =>
  BODY_MODE_OPTIONS.map((opt) => ({
    value: opt.value,
    label: t(BODY_MODE_LABEL[opt.value]),
    testid: opt.testid,
    tooltip: t(BODY_MODE_TOOLTIP[opt.value]),
  })),
);
</script>

<template>
  <div class="flex flex-1 min-h-0 flex-col">
    <ViewToolbar class="overflow-x-auto">
      <SecondaryTabs
        variant="segmented"
        :model-value="selection"
        :items="BODY_MODE_ITEMS"
        data-testid="http-body-mode"
        @update:model-value="(v) => setSelection(v as HttpBodySelection)"
      />
      <NativeSelect
        :aria-label="t('studio.http.body.codeLanguage.label')"
        v-if="tab.state.bodyMode === 'code' && tab.state.codeLanguage !== 'json'"
        variant="bordered"
        size="kira"
        data-testid="http-body-code-language"
        :model-value="tab.state.codeLanguage"
        @update:model-value="onCodeLanguageChange"
      >
        <option v-for="opt in CODE_LANGUAGE_OPTIONS" :key="opt.value" :value="opt.value">
          {{ t(opt.label.key) }}
        </option>
      </NativeSelect>
      <span class="ml-auto" />
      <TooltipIconButton
        v-if="tab.state.bodyMode === 'code' && beautifyFormat"
        icon="expand-all"
        :label="t('studio.api.common.beautify.label')"
        data-testid="http-body-beautify"
        @click="onBeautifyBody"
      />
    </ViewToolbar>

    <div
      v-if="caption"
      class="text-kira-sm text-subtle px-1.5 pt-0 pb-1"
      data-testid="http-body-content-type-caption"
    >
      {{ caption }}
    </div>

    <Alert strip v-if="beautifyError" variant="error" data-testid="http-body-beautify-error">
      <AlertDescription>{{ beautifyError }}</AlertDescription>
    </Alert>

    <MonacoHost
      v-if="tab.state.bodyMode === 'raw'"
      :doc="tab.state.body"
      ref="rawHostRef"
      language="plain"
      :range-highlights="bodyHighlights"
      :hover-source="variables && variableHoverSource(variables.hoverInfo)"
      :autocomplete="!!variables"
      :completion-sources="variables && [variableCompletionSource(variables.candidates)]"
      auto-close-brackets
      :scroll-top="bodyScroll.initial"
      @update:scroll-top="bodyScroll.save"
      @update:doc="onRawChange"
    />
    <MonacoHost
      v-else-if="tab.state.bodyMode === 'code'"
      :doc="tab.state.code"
      ref="codeHostRef"
      :language="editorLanguage"
      :range-highlights="bodyHighlights"
      :hover-source="variables && variableHoverSource(variables.hoverInfo)"
      :autocomplete="!!variables"
      :completion-sources="variables && [variableCompletionSource(variables.candidates)]"
      auto-close-brackets
      :scroll-top="bodyScroll.initial"
      @update:scroll-top="bodyScroll.save"
      @update:doc="onCodeChange"
    />
    <UrlEncodedTable
      v-else-if="tab.state.bodyMode === 'urlencoded'"
      :tab="tab"
      :variables="variables"
      :filter-query="filterQuery"
      :show-descriptions="showDescriptions"
    />
    <FormDataTable
      v-else-if="tab.state.bodyMode === 'formdata'"
      :tab="tab"
      :variables="variables"
      :filter-query="filterQuery"
      :show-descriptions="showDescriptions"
    />
    <BinaryBodyPicker v-else-if="tab.state.bodyMode === 'file'" :tab="tab" />
  </div>
</template>
