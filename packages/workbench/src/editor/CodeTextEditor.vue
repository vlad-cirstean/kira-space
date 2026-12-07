<script setup lang="ts">
import type { EditorLanguageId } from '@shared/domain/editor';
import { type Chord, SHORTCUTS, type ShortcutId } from '@shared/domain/shortcuts';
import { type MonacoModule, overflowWidgetsContainer } from '@workbench/editor/monaco';
import { monacoLanguageIdFor } from '@workbench/editor/monacoLanguages';
import { useMonacoTextEditor } from '@workbench/editor/useMonacoTextEditor';
import { computed, ref, watch } from 'vue';

type Model = import('monaco-editor').editor.ITextModel;

// Monaco for a config file (YAML, Markdown, plain text); save and submit chords bind inside it
// because Monaco consumes them first.
const props = defineProps<{
  language: EditorLanguageId;
  ariaLabel: string;
  problem?: { line: number; message: string } | null;
  readonly?: boolean;
  minLines?: number;
}>();
const emit = defineEmits<{ save: []; submit: [] }>();
const text = defineModel<string>({ required: true });

const root = ref<HTMLElement | null>(null);
const minHeight = computed(() => (props.minLines ? `${props.minLines * 20 + 16}px` : undefined));

function paintProblem(mod: MonacoModule, target: Model): void {
  const p = props.problem;
  const line = p ? Math.min(Math.max(1, p.line), target.getLineCount()) : 1;
  mod.editor.setModelMarkers(
    target,
    'kira',
    p
      ? [
          {
            startLineNumber: line,
            startColumn: 1,
            endLineNumber: line,
            endColumn: target.getLineMaxColumn(line),
            severity: mod.MarkerSeverity.Error,
            message: p.message,
          },
        ]
      : [],
  );
}

function keybindingFor(loaded: MonacoModule, id: ShortcutId): number {
  const chord: Chord = SHORTCUTS[id].chord;
  const key =
    chord.key === 'Return'
      ? loaded.KeyCode.Enter
      : loaded.KeyCode[`Key${chord.key.toUpperCase()}` as keyof typeof loaded.KeyCode];
  return (
    (chord.cmdOrCtrl ? loaded.KeyMod.CtrlCmd : 0) | (chord.shift ? loaded.KeyMod.Shift : 0) | key
  );
}

const { ready, repaint } = useMonacoTextEditor(root, text, {
  language: () => monacoLanguageIdFor(props.language),
  readonly: () => props.readonly,
  options: () => ({
    ariaLabel: props.ariaLabel,
    // Typed and pasted text lands as written: no indent guessing in a whitespace-significant file.
    autoIndent: 'none',
    fixedOverflowWidgets: true,
    overflowWidgetsDomNode: overflowWidgetsContainer(),
  }),
  onReady: (loaded, editor, model) => {
    model.updateOptions({ tabSize: 2, insertSpaces: true });
    return [
      editor.addAction({
        id: 'kira.form.save',
        label: 'kira.form.save',
        keybindings: [keybindingFor(loaded, 'form.save')],
        run: () => emit('save'),
      }),
      editor.addAction({
        id: 'kira.form.submit',
        label: 'kira.form.submit',
        keybindings: [keybindingFor(loaded, 'form.submit')],
        run: () => emit('submit'),
      }),
    ];
  },
  paint: paintProblem,
});

watch(() => props.problem, repaint);
</script>

<template>
  <div
    ref="root"
    class="monaco-host relative h-full min-h-40 overflow-hidden rounded-kira-sm border border-border"
    :style="{ minHeight }"
    :data-language="language"
  >
    <pre
      v-if="!ready"
      class="m-0 h-full overflow-auto whitespace-pre-wrap bg-bg px-2 py-2 font-data text-kira-md text-fg"
    >{{ text }}</pre>
  </div>
</template>
