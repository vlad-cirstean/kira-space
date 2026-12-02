import { t } from '@theme/i18n';
/**
 * The inline blame annotation: injected text at the end of the cursor's line,
 * `<author>, <age> · <subject>`. The request lifecycle (debounce, cache, cancellation,
 * invalidation) lives in `blameLine.ts`'s `createBlameLineController`, shared with the status-bar
 * widget. Attached through `useInlineBlame.ts` to the repo file view, diff editors and the task
 * Files viewer — this module is only the Monaco decoration, hover and reveal-in-graph action
 * rendering that controller's `state`.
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

/** Attaches the blame layer to an already-mounted, read-only editor. Call once per mount;
 *  `dispose()` on unmount or when the `inlineBlame` setting turns off. Does not own `controller` —
 *  the caller disposes that separately, since the status-bar widget shares it and may outlive this
 *  renderer (`inlineBlame` off while the tab stays mounted). The reveal-in-graph action exists only
 *  when `reveal` is given. */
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
        // Monaco drops injected text on an empty range unless this is set.
        showIfCollapsed: true,
        after: {
          // A few leading spaces so the annotation never butts against the code.
          content: `    ${annotationText(state)}`,
          inlineClassName: 'kira-blame-inline',
          // §3 point 2: never affects letter spacing — the annotation sits past the line's last
          // column, so it must never shift the glyph grid.
        },
        hoverMessage: hoverMessage(state),
      },
    };
    collection.set([decoration]);
  }

  const stopWatch = watch(controller.state, paint, { immediate: true });

  // §4.5: context-menu/keybinding route to the click-through — C11 §13's own precedent for why
  // this is an editor action and not a trusted-hover command link or a raw DOM click listener on
  // the injected text (§4.5's full reasoning).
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
