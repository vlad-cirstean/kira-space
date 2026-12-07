<script setup lang="ts">
import type { LlmPromptProblem } from '@shared/domain/llmPrompts';
import type { MonacoModule } from '@workbench/editor/monaco';
import { useMonacoTextEditor } from '@workbench/editor/useMonacoTextEditor';
import { ref, watch } from 'vue';

type Model = import('monaco-editor').editor.ITextModel;

// Plain-text Monaco for one prompt; server template errors render as markers, `insert` puts a
// variable at the caret.
const props = defineProps<{ problems?: readonly LlmPromptProblem[]; readonly?: boolean }>();
const text = defineModel<string>({ required: true });

const root = ref<HTMLElement | null>(null);

function paintProblems(monaco: MonacoModule, target: Model): void {
  monaco.editor.setModelMarkers(
    target,
    'kira',
    (props.problems ?? []).map((p) => {
      const line = Math.min(Math.max(1, p.line), target.getLineCount());
      return {
        startLineNumber: line,
        startColumn: Math.max(1, p.col),
        endLineNumber: line,
        endColumn: target.getLineMaxColumn(line),
        severity: monaco.MarkerSeverity.Error,
        message: p.message,
      };
    }),
  );
}

const { ready, editor, repaint } = useMonacoTextEditor(root, text, {
  language: () => 'plaintext',
  readonly: () => props.readonly,
  options: () => ({
    autoClosingBrackets: 'never',
    autoClosingQuotes: 'never',
    autoSurround: 'never',
  }),
  paint: paintProblems,
});

watch(() => props.problems, repaint);

defineExpose({
  insert(snippet: string): void {
    const ed = editor();
    if (!ed) return;
    const range = ed.getSelection() ?? ed.getModel()?.getFullModelRange();
    if (!range) return;
    ed.executeEdits('llm-prompt-insert', [{ range, text: snippet, forceMoveMarkers: true }]);
  },
});
</script>

<template>
  <div
    ref="root"
    class="monaco-host relative h-full min-h-40 overflow-hidden rounded-kira-sm border border-border"
  >
    <pre
      v-if="!ready"
      class="m-0 h-full overflow-auto whitespace-pre-wrap bg-bg px-2 py-2 font-data text-kira-md text-fg"
    >{{ text }}</pre>
  </div>
</template>
