<script setup lang="ts">
import type { ResponseHistorySnapshot } from '@shared/domain/responseHistory';
import { useQuery } from '@tanstack/vue-query';
import CodiconIcon from '@theme/CodiconIcon.vue';
import Disclosure from '@theme/components/Disclosure.vue';
import InlineState from '@theme/components/InlineState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { FieldDescription } from '@theme/components/ui/field';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@theme/components/ui/table';
import { type MessageKey, t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { CHANGE_TONE, TONE_TEXT } from '@theme/lib/statusTone';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { displayValue, formatBytes, formatDuration } from '@workbench/behaviour/format';
import QueryState from '@workbench/components/QueryState.vue';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { KIRA_EDITOR_THEME, loadMonaco } from '@workbench/editor/monaco';
import { monacoLanguageIdFor } from '@workbench/editor/monacoLanguages';
import { computed, nextTick, onUnmounted, ref, watch } from 'vue';
import { type BeautifyResult, beautifyJson, beautifyXml } from '../../beautify';
import { control } from '../../bridge/control';
import HttpStatusBadge from '../../components/HttpStatusBadge.vue';

// `ids` are the two History selections; the dialog picks A (older) and B (newer) by sentAt, never click order.
const props = defineProps<{ ids: [string, string] }>();
const emit = defineEmits<{ close: [] }>();

const monacoLoad = useAsyncAction(loadMonaco);
const mergeLoading = monacoLoad.pending;
const mergeHostRef = ref<HTMLElement | null>(null);
type DiffEditor = import('monaco-editor').editor.IStandaloneDiffEditor;
type TextModel = import('monaco-editor').editor.ITextModel;
let diffEditor: DiffEditor | null = null;
let originalModel: TextModel | null = null;
let modifiedModel: TextModel | null = null;

function disposeMergeView(): void {
  diffEditor?.dispose();
  diffEditor = null;
  originalModel?.dispose();
  originalModel = null;
  modifiedModel?.dispose();
  modifiedModel = null;
}

// ISO timestamps (fixed UTC width) compare lexicographically in chronological order; no Date parsing.
function ordered(
  s1: ResponseHistorySnapshot,
  s2: ResponseHistorySnapshot,
): { a: ResponseHistorySnapshot; b: ResponseHistorySnapshot } {
  return s1.entry.sentAt <= s2.entry.sentAt ? { a: s1, b: s2 } : { a: s2, b: s1 };
}
const snapshots = useQuery(() => ({
  queryKey: ['responseDiff', props.ids[0], props.ids[1]] as const,
  queryFn: async () =>
    ordered(
      ...(await Promise.all([control.historyGet(props.ids[0]), control.historyGet(props.ids[1])])),
    ),
}));
const snapA = computed(() => snapshots.data.value?.a ?? null);
const snapB = computed(() => snapshots.data.value?.b ?? null);

// Binary body on either side: summary and headers still show, only the body diff is withheld.
const bothStored = computed(() => !!snapA.value?.bodyStored && !!snapB.value?.bodyStored);

interface DetectedBody {
  format: 'json' | 'xml' | null;
  result: BeautifyResult | null;
}

// beautifyJson/beautifyXml run the same parse as scanJson/scanXml; detected once per body and reused by commonFormat and bodyTextA/B.
// The tag check mirrors ResponsePane.vue and celleditor/detect.ts: an XML parse alone accepts tagless plain text.
function detectAndBeautify(body: string): DetectedBody {
  const json = beautifyJson(body, 'indented');
  if (json.ok) return { format: 'json', result: json };
  const t = body.trim();
  if (t.length > 0 && t[0] === '<' && t[t.length - 1] === '>') {
    const xml = beautifyXml(body, 'indented');
    if (xml.ok) return { format: 'xml', result: xml };
  }
  return { format: null, result: null };
}

const detectedA = computed<DetectedBody | null>(() =>
  snapA.value ? detectAndBeautify(snapA.value.response.body) : null,
);
const detectedB = computed<DetectedBody | null>(() =>
  snapB.value ? detectAndBeautify(snapB.value.response.body) : null,
);

// Pretty-print only when both bodies share a recognised format; two minified 40 KB lines diff to nothing useful.
// beautifyJson(text, 'indented') is lossless.
const commonFormat = computed<'json' | 'xml' | null>(() => {
  const a = detectedA.value?.format ?? null;
  const b = detectedB.value?.format ?? null;
  return a && a === b ? a : null;
});

const bodyTextA = computed(() => {
  if (!snapA.value) return '';
  return commonFormat.value && detectedA.value?.result
    ? detectedA.value.result.text
    : snapA.value.response.body;
});
const bodyTextB = computed(() => {
  if (!snapB.value) return '';
  return commonFormat.value && detectedB.value?.result
    ? detectedB.value.result.text
    : snapB.value.response.body;
});

// Level 2: headers reduced by case-insensitive name to added/removed/changed/unchanged.
// Headers are keyed, not ordered prose, so a different server order stays correct.
interface HeaderRow {
  name: string;
  a: string | null;
  b: string | null;
  status: 'added' | 'removed' | 'changed' | 'unchanged';
}
const HEADER_STATUS_KEYS: Record<HeaderRow['status'], MessageKey> = {
  added: 'common.added.status',
  removed: 'common.removed.status',
  changed: 'common.changed.status',
  unchanged: 'common.diff.unchangedRow.status',
};
function headerStatusText(status: HeaderRow['status']): string {
  return t(HEADER_STATUS_KEYS[status]);
}
const headerStatusClass = (status: HeaderRow['status']): string =>
  status === 'unchanged' ? '' : TONE_TEXT[CHANGE_TONE[status]];
const headerRows = computed<HeaderRow[]>(() => {
  if (!snapA.value || !snapB.value) return [];
  const order: string[] = [];
  const mapA = new Map<string, string>();
  const mapB = new Map<string, string>();
  for (const h of snapA.value.response.headers) {
    const key = h.name.toLowerCase();
    if (!mapA.has(key)) {
      mapA.set(key, h.value);
      order.push(h.name);
    }
  }
  for (const h of snapB.value.response.headers) {
    const key = h.name.toLowerCase();
    if (!mapA.has(key) && !mapB.has(key)) order.push(h.name);
    if (!mapB.has(key)) mapB.set(key, h.value);
  }
  return order.map((name) => {
    const key = name.toLowerCase();
    const a = mapA.has(key) ? (mapA.get(key) ?? null) : null;
    const b = mapB.has(key) ? (mapB.get(key) ?? null) : null;
    let status: HeaderRow['status'];
    if (a === null) status = 'added';
    else if (b === null) status = 'removed';
    else if (a === b) status = 'unchanged';
    else status = 'changed';
    return { name, a, b, status };
  });
});
const changedHeaderRows = computed(() => headerRows.value.filter((r) => r.status !== 'unchanged'));
const unchangedHeaderRows = computed(() =>
  headerRows.value.filter((r) => r.status === 'unchanged'),
);

// Body level: Monaco's scroll-locked, line-aligned diff editor, both sides read-only.
// readOnly blocks edits; renderMarginRevertIcon/renderGutterMenu hide revert affordances (as RepoDiffView.vue).
async function buildMergeView(): Promise<void> {
  if (!bothStored.value || !snapA.value || !snapB.value) return;
  if (!(await monacoLoad.run())) return;
  const mod = await loadMonaco();
  disposeMergeView();
  await nextTick();
  if (!mergeHostRef.value) return;
  const languageId = monacoLanguageIdFor(commonFormat.value ?? 'plain');
  originalModel = mod.editor.createModel(bodyTextA.value, languageId);
  modifiedModel = mod.editor.createModel(bodyTextB.value, languageId);
  diffEditor = mod.editor.createDiffEditor(mergeHostRef.value, {
    theme: KIRA_EDITOR_THEME,
    readOnly: true,
    domReadOnly: true,
    originalEditable: false,
    renderMarginRevertIcon: false,
    renderGutterMenu: false,
    automaticLayout: true,
    renderSideBySide: true,
    renderIndicators: true,
    hideUnchangedRegions: { enabled: true },
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
  });
  diffEditor.setModel({ original: originalModel, modified: modifiedModel });
  // Text seam for tests/ui: models are static, so one attribute set suffices.
  // The diff sides are plain Monaco sub-editors, not MonacoHost, so they lack `data-kira-editor-text`.
  if (__KIRA_DEBUG_HOOKS__ && mergeHostRef.value) {
    mergeHostRef.value.setAttribute('data-kira-diff-original-text', originalModel.getValue());
    mergeHostRef.value.setAttribute('data-kira-diff-modified-text', modifiedModel.getValue());
  }
}

watch(
  () => snapshots.data.value,
  (loaded) => {
    if (loaded && bothStored.value) void buildMergeView();
  },
  { immediate: true },
);

onUnmounted(() => {
  disposeMergeView();
});
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && emit('close')">
    <DialogContent size="2xl" fixed-height data-testid="http-diff-dialog">
      <DialogHeader close-testid="http-diff-close">
        <DialogTitle>{{ t('studio.http.diff.title') }}</DialogTitle>
      </DialogHeader>
      <DialogBody flush>
        <QueryState :query="snapshots" variant="inline">
          <div v-if="snapA && snapB" class="flex h-full min-h-0 flex-col">
            <div
              class="flex shrink-0 items-center gap-2 px-2 py-1.5"
              data-testid="http-diff-summary"
            >
              <div class="flex flex-col gap-0.5">
                <span :class="[rowMeta, 'self-start']"
                  ><RelativeTime :at="snapA.entry.sentAt" /></span
                >
                <div class="flex items-center gap-1">
                  <HttpStatusBadge
                    :status="snapA.entry.status"
                    :status-text="snapA.entry.statusText"
                    data-testid="http-diff-status-a"
                  />
                  <span :class="rowMeta">{{ formatDuration(snapA.entry.elapsedMs) }}</span>
                  <span :class="rowMeta">{{ formatBytes(snapA.entry.bodyBytes) }}</span>
                </div>
              </div>
              <CodiconIcon name="arrow-right" :size="12" class="text-muted-foreground" />
              <div class="flex flex-col gap-0.5">
                <span :class="[rowMeta, 'self-start']"
                  ><RelativeTime :at="snapB.entry.sentAt" /></span
                >
                <div class="flex items-center gap-1">
                  <HttpStatusBadge
                    :status="snapB.entry.status"
                    :status-text="snapB.entry.statusText"
                    data-testid="http-diff-status-b"
                  />
                  <span :class="rowMeta">{{ formatDuration(snapB.entry.elapsedMs) }}</span>
                  <span :class="rowMeta">{{ formatBytes(snapB.entry.bodyBytes) }}</span>
                </div>
              </div>
            </div>

            <div class="max-h-40 shrink-0 overflow-auto px-2 py-1" data-testid="http-diff-headers">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead class="w-18"></TableHead>
                    <TableHead class="w-40"></TableHead>
                    <TableHead>{{ t('studio.http.diff.before.label') }}</TableHead>
                    <TableHead>{{ t('studio.http.diff.after.label') }}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  <TableRow
                    v-for="row in changedHeaderRows"
                    :key="row.name"
                    data-testid="http-diff-header-row"
                  >
                    <TableCell class="text-kira-sm" :class="headerStatusClass(row.status)">{{
                      headerStatusText(row.status)
                    }}</TableCell>
                    <TableCell class="font-data text-muted-foreground">{{ row.name }}</TableCell>
                    <TableCell class="font-data wrap-anywhere">{{ displayValue(row.a) }}</TableCell>
                    <TableCell class="font-data wrap-anywhere">{{ displayValue(row.b) }}</TableCell>
                  </TableRow>
                </TableBody>
              </Table>
              <Disclosure
                v-if="unchangedHeaderRows.length > 0"
                :label="
                  t('studio.http.diff.unchanged.status', { count: unchangedHeaderRows.length })
                "
                meta
              >
                <Table>
                  <TableBody>
                    <TableRow
                      v-for="row in unchangedHeaderRows"
                      :key="row.name"
                      data-testid="http-diff-header-row-unchanged"
                    >
                      <TableCell class="w-18 text-kira-sm" :class="headerStatusClass(row.status)">{{
                        headerStatusText(row.status)
                      }}</TableCell>
                      <TableCell class="w-40 font-data text-muted-foreground">{{
                        row.name
                      }}</TableCell>
                      <TableCell class="font-data wrap-anywhere">{{ row.a }}</TableCell>
                      <TableCell class="font-data wrap-anywhere">{{ row.b }}</TableCell>
                    </TableRow>
                  </TableBody>
                </Table>
              </Disclosure>
            </div>

            <Alert v-if="!bothStored" variant="info" data-testid="http-diff-not-comparable">
              <AlertDescription>
                {{ t('studio.http.diff.notKept.description') }}
              </AlertDescription>
            </Alert>
            <template v-else>
              <FieldDescription v-if="!commonFormat" class="shrink-0 px-2 py-1">{{
                t('studio.http.diff.rawBytes.description')
              }}</FieldDescription>
              <InlineState v-if="mergeLoading" kind="loading">{{
                t('studio.http.diff.loadingMerge.loading')
              }}</InlineState>
              <div
                ref="mergeHostRef"
                class="flex-1 min-h-0 overflow-auto [&_.monaco-diff-editor]:h-full"
                data-testid="http-diff-merge"
              ></div>
            </template>
          </div>
        </QueryState>
      </DialogBody>
    </DialogContent>
  </Dialog>
</template>
