<script setup lang="ts">
// A drop-in for `CodeMirrorHost.vue` — same prop names, same emits, same exposed
// methods, so every mount site changes only its import and its tag name. Two prop *types* change
// because their old types were CodeMirror types; everything else here is deliberately the
// same shape as `CodeMirrorHost.vue`, restated for Monaco's own API rather than redesigned.

import type { EditorLanguageId } from '@shared/domain/editor';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import {
  KIRA_EDITOR_THEME,
  loadMonaco,
  type MonacoModule,
  overflowWidgetsContainer,
} from '@workbench/editor/monaco';
import { monacoLanguageIdFor } from '@workbench/editor/monacoLanguages';
import type { RangeHighlight } from '@workbench/editor/ranges';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useSettingsStore } from '../../state/settings';
import type { SqlDialect } from '../views/shared/sqlIdent';
import { pumpChunks, textChunks } from './chunkedText';
import type {
  EditorCompletion,
  EditorCompletionKind,
  EditorCompletionResult,
  EditorCompletionSource,
} from './completion';
import type { ConsoleDiagnostic } from './diagnostics';
import { type ConsoleHoverInfo, escapeMarkdownSyntaxTokens, fenceMarkdownValue } from './hoverInfo';

// `import('monaco-editor').X` inline type references, not a static `import type {...}` — this
// ambient module's own established style for its types.
type StandaloneCodeEditor = import('monaco-editor').editor.IStandaloneCodeEditor;
type TextModel = import('monaco-editor').editor.ITextModel;
type DecorationsCollection = import('monaco-editor').editor.IEditorDecorationsCollection;
type ConstructionOptions = import('monaco-editor').editor.IStandaloneEditorConstructionOptions;
type MonacoDisposable = import('monaco-editor').IDisposable;
type CompletionItemProvider = import('monaco-editor').languages.CompletionItemProvider;
type HoverProvider = import('monaco-editor').languages.HoverProvider;
type CompletionItemKind = import('monaco-editor').languages.CompletionItemKind;
type MonacoRange = import('monaco-editor').IRange;
type MarkdownString = import('monaco-editor').IMarkdownString;
type DeltaDecoration = import('monaco-editor').editor.IModelDeltaDecoration;
type MarkerData = import('monaco-editor').editor.IMarkerData;

const props = defineProps<{
  language: EditorLanguageId;
  /** Only consulted when `language === 'sql'` — kept for prop-shape parity with
   *  `CodeMirrorHost.vue`; Monaco's own `sql` Monarch has no per-dialect keyword set (P60b's own
   *  scope owns SQL language services proper). */
  sqlDialect?: SqlDialect;
  readonly?: boolean;
  autocomplete?: boolean;
  /** Pure data in, pure data out. */
  completionSources?: readonly EditorCompletionSource[];
  lintSource?: (doc: string) => ConsoleDiagnostic[];
  /** Pure lookup; no CodeMirror glue needed. */
  hoverSource?: (doc: string, offset: number) => ConsoleHoverInfo | null;
  /** Blends into the surface it sits on: no gutter, padding, scrollbar or own background. */
  flush?: boolean;
  /** The save chord emits `save`; Monaco consumes it before the view handler otherwise. */
  saveCommand?: boolean;
  /** Wraps regardless of the appearance setting. */
  forceWrap?: boolean;
  rangeHighlights?: (doc: string) => readonly RangeHighlight[];
  autoCloseBrackets?: boolean;
  keepSelectionOnExternalSync?: boolean;
  /** Restored once the first content lands (the proof window's saved query scroll). */
  scrollTop?: number;
  /** Caret offset restored with the first content, before `scrollTop`; never scrolls to it. */
  cursor?: number;
}>();

const docModel = defineModel<string>('doc', { required: true });
const emit = defineEmits<{
  'update:cursor': [pos: number];
  'update:scrollTop': [top: number];
  'update:contentHeight': [height: number];
  /** The first content is in and `scrollTop` is applied and painted. */
  ready: [];
  save: [];
}>();

const settingsStore = useSettingsStore();

const rootRef = ref<HTMLElement | null>(null);
// Renders the raw doc as text while `loadMonaco()` is in flight, never an empty box. The pending <pre>
// sits inside `rootRef`, which `editor.create` measures synchronously; a full-doc <pre> forced a layout
// of megabytes of wrapped text there, so cap it.
const PENDING_PREVIEW_CHARS = 16_384;
// Above this, yield one painted frame before Monaco work so the capped preview shows first.
const LARGE_DOC_CHARS = 262_144;
// Read-only docs over LARGE_DOC_CHARS fill in chunks this size, a frame apart: one `setValue` of a
// multi-MB doc blocked the main thread for over a second.
const FILL_CHUNK_CHARS = 262_144;

const previewShown = ref(true);
const previewDoc = computed(() =>
  docModel.value.length > PENDING_PREVIEW_CHARS
    ? docModel.value.slice(0, PENDING_PREVIEW_CHARS)
    : docModel.value,
);
let fillCtrl: AbortController | null = null;
// Plain flag marking an external write; no annotation machinery needed.
let applyingExternal = false;
let filling = false;
const cancelFill = (): void => {
  if (!fillCtrl) return;
  fillCtrl.abort();
  fillCtrl = null;
  filling = false;
  applyingExternal = false;
};
let lastAppliedDoc: string | null = null;
let lastAppliedVersionId = -1;

// Never a ref/shallowRef/reactive: Vue must not proxy Monaco's internals on every keystroke.
let mod: MonacoModule | null = null;
let editor: StandaloneCodeEditor | null = null;
let model: TextModel | null = null;
let decorations: DecorationsCollection | null = null;
let completionDisposable: MonacoDisposable | null = null;
let hoverDisposable: MonacoDisposable | null = null;
let wrapDisposable: MonacoDisposable | null = null;
const SAVE_ACTION = 'kira.save';
let actionDisposables: MonacoDisposable[] = [];

function resolveWordWrap(): 'on' | 'off' {
  if (props.forceWrap) return 'on';
  return settingsStore.appearance.wordWrap ? 'on' : 'off';
}

// Wrap-on-type for a non-empty selection, on Monaco's `onKeyDown` instead of `autoSurround`, which has no
// carve-out for a whole-document selection (`mongo.spec.ts` needs Select-All-then-retype to stay a plain
// replace). `autoSurround` stays 'never'; this is the only wrap source. Unconditional, not gated by
// `autoCloseBrackets`: wrapping a non-empty selection is not what empty-pair auto-close would "fix".
const WRAP_PAIRS: Record<string, string> = {
  '(': ')',
  '[': ']',
  '{': '}',
  "'": "'",
  '"': '"',
  '`': '`',
};

// Select All, Undo and Redo are the only core commands built on `EditorOrNativeTextInputCommand`; its
// "editor has focus" check (`getFocusedCodeEditor()?.hasTextFocus()`) returns false in WebKit though the
// `.inputarea` textarea holds DOM focus (cause not chased; Monaco's tracking lags a same-tick focus +
// keypress; verified against pinned 0.56.0). They then fall to a native `execCommand` on the hidden
// textarea: a no-op for Undo/Redo, same-node-only for Select All. Handle each via the model API directly,
// as Monaco's focused branch would.
function attachWrapOnType(ed: StandaloneCodeEditor, m: TextModel): MonacoDisposable {
  return ed.onKeyDown((e) => {
    // `.toLowerCase()`, not a literal character: a real keypress always reports a lowercase
    // `key` when unshifted, but `page.keyboard.press('Control+A')` (several specs' own
    // capitalised `SELECT_ALL` constant) makes Playwright synthesize the browser event with the
    // literal key name it was given, `key: 'A'`, capital and shiftless both.
    const lowerKey = e.browserEvent.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && !e.altKey) {
      if (!e.shiftKey && lowerKey === 'a') {
        e.preventDefault();
        e.stopPropagation();
        ed.setSelection(m.getFullModelRange());
        return;
      }
      if (lowerKey === 'z') {
        e.preventDefault();
        e.stopPropagation();
        void (e.shiftKey ? m.redo() : m.undo());
        return;
      }
      // Ctrl+Y (not Cmd+Y, which is a no-op here): the Windows/Linux-only alternate redo chord.
      if (e.ctrlKey && !e.metaKey && !e.shiftKey && lowerKey === 'y') {
        e.preventDefault();
        e.stopPropagation();
        void m.redo();
        return;
      }
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = e.browserEvent.key;
    const close = WRAP_PAIRS[key];
    if (!close) return;
    const sel = ed.getSelection();
    if (!sel || sel.isEmpty()) return;
    const from = m.getOffsetAt(sel.getStartPosition());
    const to = m.getOffsetAt(sel.getEndPosition());
    // A whole-document selection (Select All, then retype) is a "replace everything" click, not a
    // "wrap everything" one — see `wrapSelection.ts:37`'s identical carve-out.
    if (from === 0 && to === m.getValue().length) return;
    e.preventDefault();
    e.stopPropagation();
    const selected = m.getValueInRange(sel);
    ed.executeEdits('kira-wrap-selection', [{ range: sel, text: `${key}${selected}${close}` }]);
    const newFrom = m.getPositionAt(from + key.length);
    const newTo = m.getPositionAt(to + key.length);
    ed.setSelection({
      startLineNumber: newFrom.lineNumber,
      startColumn: newFrom.column,
      endLineNumber: newTo.lineNumber,
      endColumn: newTo.column,
    });
  });
}

function kindFor(m: MonacoModule, type?: EditorCompletionKind): CompletionItemKind {
  const K = m.languages.CompletionItemKind;
  switch (type) {
    case 'variable':
      return K.Variable;
    case 'method':
      return K.Method;
    case 'function':
      return K.Function;
    case 'class':
      return K.Class;
    case 'keyword':
      return K.Keyword;
    case 'property':
      return K.Property;
    default:
      return K.Text;
  }
}

function languageId(): string {
  return monacoLanguageIdFor(props.language);
}

function hasCompletion(): boolean {
  return Boolean(props.completionSources?.length);
}

// Word-based suggestions stay off whenever completion is this host's own: with `autocomplete` on
// and no source (a cold SQL console), Monaco's default popped a stale-word suggestion mid-typing.
function wordBasedSuggestions(): 'off' | undefined {
  return props.autocomplete || hasCompletion() ? 'off' : undefined;
}

// Registered per host instance and model-scoped (empty suggestions for any other model): Monaco's provider
// registry is global per language id, so an unscoped one would leak completions into other panes.
function buildCompletionProvider(m: MonacoModule): CompletionItemProvider {
  return {
    // Without trigger characters Monaco re-invokes a provider only as a word continues, never right
    // after `.`, `$` or `{` — the positions this app's sources key off.
    triggerCharacters: ['.', '$', '{'],
    provideCompletionItems(candidateModel, position, context) {
      if (candidateModel !== model || !hasCompletion()) return { suggestions: [] };
      const doc = candidateModel.getValue();
      const offset = candidateModel.getOffsetAt(position);
      // Ctrl+Space is `Invoke`; sources gating an empty-word position on `explicit` need it.
      const explicit = context.triggerKind === m.languages.CompletionTriggerKind.Invoke;
      const ctx = { doc, offset, explicit };

      const toSuggestions = (result: EditorCompletionResult) => {
        const start = candidateModel.getPositionAt(result.from);
        const range: MonacoRange = {
          startLineNumber: start.lineNumber,
          startColumn: start.column,
          endLineNumber: position.lineNumber,
          endColumn: position.column,
        };
        return result.options.map((opt: EditorCompletion, index: number) => ({
          label: opt.label,
          kind: kindFor(m, opt.type),
          detail: opt.detail,
          // A source's `snippet` already uses Monaco's `$0` syntax; only the rule is set here.
          insertText: opt.snippet ?? opt.insert ?? opt.label,
          insertTextRules: opt.snippet
            ? m.languages.CompletionItemInsertTextRule.InsertAsSnippet
            : undefined,
          // Boosted entries sort first, stable among equals via the zero-padded index.
          sortText: `${opt.boost ? 0 : 1}${String(index).padStart(4, '0')}`,
          range,
        }));
      };

      for (const source of props.completionSources ?? []) {
        const result = source(ctx);
        if (result) return { suggestions: toSuggestions(result), incomplete: result.incomplete };
      }

      return { suggestions: [] };
    },
  };
}

// Registered per host instance, model-scoped like completion.
function buildHoverProvider(): HoverProvider {
  return {
    provideHover(candidateModel, position) {
      if (candidateModel !== model || !props.hoverSource) return null;
      const offset = candidateModel.getOffsetAt(position);
      const info = props.hoverSource(candidateModel.getValue(), offset);
      if (!info) return null;
      const start = candidateModel.getPositionAt(info.from);
      const end = candidateModel.getPositionAt(info.to);
      const contents: MarkdownString[] = [];
      // `value` becomes one fenced block so a pretty-printed value keeps its line breaks. The fence length
      // is content-aware (`fenceMarkdownValue`) so a value containing a triple backtick cannot close it early.
      if (info.value !== undefined) {
        contents.push({ value: fenceMarkdownValue(info.value) });
      }
      // `supportHtml: false` blocks raw HTML only — Markdown syntax inside `line` (a table/
      // column name, a COMMENT ON COLUMN description, …) still rendered: a `[text](url)` comment
      // became a clickable link, `_x_`/`__init__` names rendered as italic/bold. Escaped so `line`
      // always renders as the literal text it is.
      for (const line of info.lines) {
        contents.push({ value: escapeMarkdownSyntaxTokens(line), supportHtml: false });
      }
      return {
        range: {
          startLineNumber: start.lineNumber,
          startColumn: start.column,
          endLineNumber: end.lineNumber,
          endColumn: end.column,
        },
        contents,
      };
    },
  };
}

function registerProviders(m: MonacoModule, id: string): void {
  completionDisposable?.dispose();
  completionDisposable = null;
  hoverDisposable?.dispose();
  hoverDisposable = null;
  if (hasCompletion()) {
    completionDisposable = m.languages.registerCompletionItemProvider(
      id,
      buildCompletionProvider(m),
    );
  }
  if (props.hoverSource) {
    hoverDisposable = m.languages.registerHoverProvider(id, buildHoverProvider());
  }
}

// Decorations collection rebuilt on content change and on a `rangeHighlights` prop-identity change.
function repaintRanges(): void {
  if (!decorations) return;
  if (!model || !props.rangeHighlights) {
    decorations.set([]);
    return;
  }
  const text = model.getValue();
  const built: DeltaDecoration[] = [];
  for (const r of props.rangeHighlights(text)) {
    // The same offset-validity filter `variableHighlight.ts:28` keeps — a caller's ranges can be
    // one keystroke stale.
    if (!(r.from >= 0 && r.from < r.to && r.to <= text.length)) continue;
    const start = model.getPositionAt(r.from);
    const end = model.getPositionAt(r.to);
    built.push({
      range: {
        startLineNumber: start.lineNumber,
        startColumn: start.column,
        endLineNumber: end.lineNumber,
        endColumn: end.column,
      },
      options: { inlineClassName: r.class, inlineClassNameAffectsLetterSpacing: false },
    });
  }
  decorations.set(built);
}

// Debounced by `TIMING.preview` into `editor.setModelMarkers`: themed wavy underline plus hover, no gutter or lint panel.
const runLint = useDebounceFn(
  (
    m: MonacoModule,
    targetModel: TextModel,
    source: (text: string) => readonly ConsoleDiagnostic[],
  ) => {
    if (targetModel.isDisposed()) return;
    const markers: MarkerData[] = source(targetModel.getValue()).map((d) => {
      const start = targetModel.getPositionAt(d.from);
      const end = targetModel.getPositionAt(d.to);
      return {
        startLineNumber: start.lineNumber,
        startColumn: start.column,
        endLineNumber: end.lineNumber,
        endColumn: end.column,
        severity: d.severity === 'error' ? m.MarkerSeverity.Error : m.MarkerSeverity.Warning,
        message: d.message,
      };
    });
    m.editor.setModelMarkers(targetModel, 'kira', markers);
  },
  TIMING.preview,
);

function scheduleLint(m: MonacoModule): void {
  if (!model || !props.lintSource) {
    runLint.cancel();
    if (model) m.editor.setModelMarkers(model, 'kira', []);
    return;
  }
  void runLint(m, model, props.lintSource);
}

function applyBaseOptions(): ConstructionOptions {
  return {
    automaticLayout: true,
    readOnly: props.readonly,
    domReadOnly: props.readonly,
    // A read-only view has no caret worth marking; the lane's canvas paints a frame late, so a
    // capture could land before or after it.
    hideCursorInOverviewRuler: props.readonly,
    lineNumbers: 'on',
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
    renderLineHighlight: 'none',
    folding: false,
    glyphMargin: false,
    fixedOverflowWidgets: true,
    // `fixedOverflowWidgets` alone keeps a widget a DOM descendant of this host
    // (only escaping ancestor `overflow: hidden` visually, via `position: fixed`) — this is what
    // reparents it to `document.body`, matching capability 20's own requirement and
    // `CodeMirrorHost.vue`'s old `tooltips({ parent: document.body })`.
    overflowWidgetsDomNode: overflowWidgetsContainer(),
    wordWrap: resolveWordWrap(),
    autoSurround: 'never', // §4.6: this host's own onKeyDown handler owns wrap-on-type instead.
    autoClosingBrackets: props.autoCloseBrackets ? 'languageDefined' : 'never',
    autoClosingQuotes: props.autoCloseBrackets ? 'languageDefined' : 'never',
    quickSuggestions: Boolean(props.autocomplete),
    quickSuggestionsDelay: 0,
    suggestOnTriggerCharacters: Boolean(props.autocomplete),
    acceptSuggestionOnEnter: 'off',
    tabCompletion: 'on',
    wordBasedSuggestions: wordBasedSuggestions(),
    occurrencesHighlight: 'off',
    hover: { delay: TIMING.hoverInfo, above: true },
    fontFamily: settingsStore.appearance.fontFamily,
    fontSize: settingsStore.appearance.fontSize,
    padding: { top: 8, bottom: 8 },
    ...(props.flush
      ? {
          lineNumbers: 'off' as const,
          lineDecorationsWidth: 0,
          lineNumbersMinChars: 0,
          padding: { top: 0, bottom: 0 },
          // Multiplier: sibling content text uses leading-normal (1.5).
          lineHeight: 1.5,
          guides: { indentation: false, bracketPairs: false },
          overviewRulerLanes: 0,
          overviewRulerBorder: false,
          hideCursorInOverviewRuler: true,
          scrollbar: { horizontal: 'hidden' as const, alwaysConsumeMouseWheel: false },
        }
      : {}),
  };
}

function finishFill(m: TextModel, doc: string): void {
  filling = false;
  lastAppliedDoc = doc;
  lastAppliedVersionId = m.getVersionId();
  repaintRanges();
  if (mod) scheduleLint(mod);
  updateDebugHook();
}

// Replaces the model's content with `doc`. Read-only large docs stream in line-aligned chunks (no
// undo entries: `applyEdits`), yielding a frame between them; a newer fill or unmount cancels.
async function fillModel(doc: string, onFirstContent?: () => void): Promise<void> {
  const target = model;
  if (!target) return;
  cancelFill();
  const ctrl = new AbortController();
  fillCtrl = ctrl;
  filling = true;
  applyingExternal = true;
  lastAppliedVersionId = -1;
  try {
    if (!props.readonly || doc.length <= LARGE_DOC_CHARS) {
      target.setValue(doc);
      onFirstContent?.();
      finishFill(target, doc);
      return;
    }
    target.setValue('');
    const done = await pumpChunks(
      textChunks(doc, { chunkChars: FILL_CHUNK_CHARS, lineAligned: true }),
      (chunk) => {
        const line = target.getLineCount();
        const col = target.getLineMaxColumn(line);
        target.applyEdits([
          {
            range: { startLineNumber: line, startColumn: col, endLineNumber: line, endColumn: col },
            text: chunk,
          },
        ]);
        if (onFirstContent) {
          onFirstContent();
          onFirstContent = undefined;
        }
      },
      { signal: ctrl.signal },
    );
    if (!done || model !== target) return;
    finishFill(target, doc);
  } finally {
    if (fillCtrl === ctrl) {
      fillCtrl = null;
      filling = false;
      applyingExternal = false;
    }
  }
}

onMounted(async () => {
  const resolved = await loadMonaco();
  // Unmounted while the import was in flight — dispose nothing, mount nothing.
  if (!rootRef.value) return;
  if (docModel.value.length > LARGE_DOC_CHARS) {
    await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
    if (!rootRef.value) return;
  }
  mod = resolved;

  // Empty first, filled after `create`: the doc never enters the editor's construction path.
  model = mod.editor.createModel('', languageId());
  editor = mod.editor.create(rootRef.value, {
    ...applyBaseOptions(),
    model,
    theme: KIRA_EDITOR_THEME,
  });
  decorations = editor.createDecorationsCollection();
  if (props.saveCommand) {
    actionDisposables.push(
      editor.addAction({
        id: SAVE_ACTION,
        label: SAVE_ACTION,
        keybindings: [mod.KeyMod.CtrlCmd | mod.KeyCode.KeyS],
        run: () => emit('save'),
      }),
    );
  }
  wrapDisposable = attachWrapOnType(editor, model);
  registerProviders(mod, languageId());
  model.onDidChangeContent(() => {
    if (filling) return;
    if (!applyingExternal) docModel.value = model?.getValue() ?? '';
    repaintRanges();
    if (mod) scheduleLint(mod);
    updateDebugHook();
  });
  // Remove the pending <pre> once Monaco's DOM holds the first content (Vue batches the v-if), so
  // neither is ever missing.
  void fillModel(docModel.value, () => {
    previewShown.value = false;
  }).then(() => {
    if (!editor) return;
    editor.layout();
    if (props.cursor && model) {
      editor.setPosition(model.getPositionAt(Math.min(props.cursor, model.getValueLength())));
    }
    if (props.scrollTop) editor.setScrollTop(props.scrollTop);
    emit('update:contentHeight', editor.getContentHeight());
    requestAnimationFrame(() => requestAnimationFrame(() => emit('ready')));
  });
  editor.onDidScrollChange((e) => {
    if (e.scrollTopChanged) emit('update:scrollTop', e.scrollTop);
  });
  editor.onDidContentSizeChange((e) => {
    if (e.contentHeightChanged) emit('update:contentHeight', e.contentHeight);
  });
  editor.onDidChangeCursorPosition((e) => {
    if (!model) return;
    emit('update:cursor', model.getOffsetAt(e.position));
  });
});

onUnmounted(() => {
  cancelFill();
  runLint.cancel();
  decorations?.clear();
  decorations = null;
  completionDisposable?.dispose();
  completionDisposable = null;
  hoverDisposable?.dispose();
  hoverDisposable = null;
  wrapDisposable?.dispose();
  wrapDisposable = null;
  for (const d of actionDisposables) d.dispose();
  actionDisposables = [];
  editor?.dispose();
  editor = null;
  model?.dispose();
  model = null;
});

// tests/ui text-reading seam: Monaco virtualises `.view-lines`, so a full read needs the model, not the
// DOM. Compiled out of non-debug builds (`__KIRA_DEBUG_HOOKS__`, as main.ts's `window.__kira*` hooks).
function updateDebugHook(): void {
  if (!__KIRA_DEBUG_HOOKS__) return;
  rootRef.value?.setAttribute('data-kira-editor-text', model?.getValue() ?? '');
}

defineExpose({
  focus: (): void => editor?.focus(),
  // `getTargetAtClientPoint` + `getOffsetAt`; `null` when the point is outside any character.
  posAtCoords: (x: number, y: number): number | null => {
    if (!editor || !model) return null;
    const target = editor.getTargetAtClientPoint(x, y);
    return target?.position ? model.getOffsetAt(target.position) : null;
  },
  scrollRangeIntoView: (from: number, to: number): void => {
    if (!editor || !model) return;
    const start = model.getPositionAt(from);
    const end = model.getPositionAt(to);
    editor.revealRangeInCenter({
      startLineNumber: start.lineNumber,
      startColumn: start.column,
      endLineNumber: end.lineNumber,
      endColumn: end.column,
    });
  },
  setCursor: (pos: number): void => {
    if (!editor || !model) return;
    const clamped = Math.min(Math.max(0, pos), model.getValue().length);
    const position = model.getPositionAt(clamped);
    editor.setPosition(position);
    editor.revealPositionInCenter(position);
  },
  setDoc: applyExternalDoc,
  // Inserts at the caret (end of text if none), spaced off a preceding word, and refocuses.
  insertText: (text: string): void => {
    if (!editor || !model) return;
    const caret = editor.getPosition();
    const offset = caret ? model.getOffsetAt(caret) : model.getValueLength();
    const before = model.getValue().slice(0, offset);
    const insert = (before !== '' && !/[\s(]$/.test(before) ? ' ' : '') + text;
    const at = model.getPositionAt(offset);
    editor.executeEdits('insert-text', [
      {
        range: {
          startLineNumber: at.lineNumber,
          startColumn: at.column,
          endLineNumber: at.lineNumber,
          endColumn: at.column,
        },
        text: insert,
      },
    ]);
    editor.setPosition(model.getPositionAt(offset + insert.length));
    editor.focus();
  },
});

// The prop alone cannot express "write this again": `doc` is a string, so an equal value triggers no
// watcher and the editor keeps text the owner replaced. `setDoc` is that write, callable imperatively.
function applyExternalDoc(doc: string): void {
  if (!editor || !model) return;
  // Guards the editable round trip — same as `CodeMirrorHost.vue:329`. While the model is
  // untouched since the last write, compare against the remembered string (no `getValue()` copy).
  const unchanged =
    model.getVersionId() === lastAppliedVersionId ? lastAppliedDoc : model.getValue();
  if (doc === unchanged) return;
  const currentPosition = editor.getPosition();
  const priorOffset = currentPosition ? model.getOffsetAt(currentPosition) : 0;
  if (props.readonly) {
    // Nothing to undo on a read-only host: `setValue`/chunked `applyEdits` keep no copy of the
    // previous doc. Large docs stream in; the position reset below applies to the first chunk.
    void fillModel(doc);
  } else {
    // Hard undo boundary around every editable external write: both `pushStackElement()` calls are
    // mandatory (one alone leaves the write mergeable on one side); `setValue` would discard the undo stack.
    cancelFill();
    applyingExternal = true;
    model.pushStackElement();
    model.pushEditOperations(null, [{ range: model.getFullModelRange(), text: doc }], () => null);
    model.pushStackElement();
    applyingExternal = false;
    lastAppliedDoc = doc;
    lastAppliedVersionId = model.getVersionId();
  }
  if (props.keepSelectionOnExternalSync) {
    const clamped = Math.min(priorOffset, doc.length);
    const position = model.getPositionAt(clamped);
    editor.setPosition(position);
    editor.revealPositionInCenter(position);
  } else {
    editor.setPosition({ lineNumber: 1, column: 1 });
    editor.setScrollTop(0);
  }
}

watch(
  () => docModel.value,
  (doc) => applyExternalDoc(doc),
);

watch(
  () => [props.language, props.sqlDialect],
  () => {
    if (!mod || !model) return;
    const id = languageId();
    mod.editor.setModelLanguage(model, id);
    registerProviders(mod, id);
  },
);

watch(
  () => props.readonly,
  (readOnly) => {
    editor?.updateOptions({
      readOnly,
      domReadOnly: readOnly,
      hideCursorInOverviewRuler: readOnly,
    });
  },
);

watch(
  () => [props.autocomplete, props.completionSources],
  () => {
    if (!mod) return;
    editor?.updateOptions({
      quickSuggestions: Boolean(props.autocomplete),
      suggestOnTriggerCharacters: Boolean(props.autocomplete),
      wordBasedSuggestions: wordBasedSuggestions(),
    });
    registerProviders(mod, languageId());
  },
);

watch(
  () => props.lintSource,
  () => {
    if (mod) scheduleLint(mod);
  },
);

watch(
  () => props.hoverSource,
  () => {
    if (mod) registerProviders(mod, languageId());
  },
);

watch(
  () => props.rangeHighlights,
  () => repaintRanges(),
);

watch(
  () => props.autoCloseBrackets,
  (on) => {
    editor?.updateOptions({
      autoClosingBrackets: on ? 'languageDefined' : 'never',
      autoClosingQuotes: on ? 'languageDefined' : 'never',
    });
  },
);

watch(
  () => settingsStore.appearance.wordWrap,
  () => {
    editor?.updateOptions({ wordWrap: resolveWordWrap() });
  },
);

watch(
  () => [settingsStore.appearance.fontFamily, settingsStore.appearance.fontSize],
  () => {
    if (!editor) return;
    editor.updateOptions({
      fontFamily: settingsStore.appearance.fontFamily,
      fontSize: settingsStore.appearance.fontSize,
    });
    editor.layout();
  },
);
</script>

<template>
  <!-- Single root, not two siblings: a multi-root template drops `$attrs` fallthrough, silently losing a
       call site's `data-testid`/`class` on `<MonacoHost>`, which every mount site's drop-in contract needs.
       Monaco mounts into this div (`rootRef`); the pending <pre> is its child, removed by `v-if` when
       `previewShown` flips false (one microtask of overlap, never observable).

       No `data-testid` on the root: a static attribute would win the fallthrough merge over a call
       site's (`class`/`style` concatenate; for other attributes the child's value wins). `.monaco-host`
       (which merges) is what `tests/ui/support/editorText.ts` and UI specs use to find the host. -->
  <div
    ref="rootRef"
    class="monaco-host h-full min-h-0 overflow-hidden"
    :class="[
      flush &&
        '[&_.monaco-editor]:[--vscode-editor-background:transparent] [&_.monaco-editor]:[--vscode-editorGutter-background:transparent] [&_.monaco-editor]:bg-transparent! [&_.monaco-editor-background]:bg-transparent! [&_.margin]:bg-transparent!',
    ]"
  >
    <pre
      v-if="previewShown"
      class="m-0 font-data text-kira-md text-fg overflow-auto"
      :class="[
        flush ? 'bg-transparent' : 'bg-bg',
        flush ? 'p-0' : 'py-2 px-0',
        'whitespace-pre-wrap',
        forceWrap && 'break-words',
      ]"
      v-text="previewDoc"
    ></pre>
  </div>
</template>

<style scoped>
@reference "@theme/base.css";
/* Kept CSS: Monaco builds this DOM at runtime and injects unlayered styles; :global rules reach
   widgets Monaco reparents to document.body. */

/* `.monaco-host` stays a bare marker: tests/ui/support/editorText.ts and UI specs find the host by it, and
   every :deep()/:global() rule below anchors on it (no template to put a class on Monaco's child DOM).
   `.kira-ed-var*` live in the shared `studio/editor/edDecorations.css`, imported from workbench.css. */
.monaco-host :deep(.kira-ed-find-match) {
  @apply bg-search-match;
}

.monaco-host :deep(.kira-ed-find-match-current) {
  @apply bg-search-match-current;
}

/* Hover widget's value/caption split. `:global()`, not `:deep()`: `overflowWidgetsDomNode`
   (`editor/monaco.ts`) reparents every hover/suggest widget from every MonacoHost to one shared
   `document.body`-level container, so none is a DOM descendant of `.monaco-host`. */
:global(.monaco-hover) {
  @apply z-(--kira-z-tooltip);
}

:global(.monaco-hover .hover-contents pre) {
  @apply bg-field border border-border rounded-kira-sm py-1 px-1.5;
}

:global(.monaco-hover .hover-contents p) {
  @apply font-ui text-kira-md text-muted-foreground;
}

:global(.suggest-widget) {
  @apply z-(--kira-z-tooltip);
}
</style>
