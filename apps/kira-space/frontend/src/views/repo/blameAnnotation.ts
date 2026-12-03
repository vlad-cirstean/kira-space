import { t } from '@theme/i18n';
/**
 * Inline blame annotation `<author>, <age> · <subject>` at the cursor line end; `blameLine.ts`'s
 * controller owns the lifecycle, this renders its `state`.
 */
import { watch } from 'vue';
import {
  type BlameLineController,
  type BlameLineState,
  blameLineText,
  blameLineTooltip,
} from './blameLine';
import type { MonacoModule } from './monaco';

type CodeEditor = import('monaco-editor').editor.IStandaloneCodeEditor;
type DeltaDecoration = import('monaco-editor').editor.IModelDeltaDecoration;

export interface BlameAnnotationHandle {
  dispose(): void;
}

type LineState = Extract<BlameLineState, { kind: 'uncommitted' | 'resolved' }>;

function annotationText(state: LineState): string {
  return state.kind === 'uncommitted'
    ? t('common.changes.uncommitted.label')
    : blameLineText(state);
}

function hoverMessage(state: LineState): { value: string }[] {
  if (state.kind === 'uncommitted') return [{ value: t('space.repo.blame.uncommitted.tooltip') }];
  const { subject, author, date } = blameLineTooltip(state);
  return [subject, t('common.commaPair.label', { first: author, second: date })].map((value) => ({
    value,
  }));
}

/**
 * Attaches blame to a mounted read-only editor; `dispose()` on unmount or setting off. Does not own
 * `controller`: the status-bar widget shares it.
 */
export function attachBlameAnnotation(
  mod: MonacoModule,
  editor: CodeEditor,
  controller: BlameLineController,
  reveal?: (sha: string) => void,
): BlameAnnotationHandle {
  const collection = editor.createDecorationsCollection([]);

  function paint(state: BlameLineState): void {
    if (state.kind === 'none') {
      collection.set([]);
      return;
    }
    const model = editor.getModel();
    if (!model || state.line > model.getLineCount()) {
      collection.set([]);
      return;
    }
    const maxCol = model.getLineMaxColumn(state.line);
    const decoration: DeltaDecoration = {
      range: new mod.Range(state.line, maxCol, state.line, maxCol),
      options: {
        // Monaco drops injected text on an empty range unless set.
        showIfCollapsed: true,
        after: {
          // Leading spaces keep the annotation off the code.
          content: `    ${annotationText(state)}`,
          inlineClassName: 'kira-blame-inline',
          // The annotation sits past the last column, so it must not shift the glyph grid.
        },
        hoverMessage: hoverMessage(state),
      },
    };
    collection.set([decoration]);
  }

  const stopWatch = watch(controller.state, paint, { immediate: true });

  // An editor action, not a hover command link or raw DOM click listener on injected text.
  const revealAction = reveal
    ? editor.addAction({
        id: 'kira.blame.revealCommit',
        label: t('space.repo.blame.openInGraph.label'),
        contextMenuGroupId: 'kiraBlame',
        run: () => {
          const state = controller.state.value;
          if (state.kind === 'resolved') reveal(state.sha);
        },
      })
    : undefined;

  return {
    dispose(): void {
      stopWatch();
      revealAction?.dispose();
      collection.clear();
    },
  };
}
