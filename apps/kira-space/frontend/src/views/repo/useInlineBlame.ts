// A composable since it owns Vue lifecycle (two watches and a status-bar publish subscription):
// `attach()` starts it, `dispose()` tears it down.
import { watch } from 'vue';
import { gitTransportFor } from '../../repo/git/transport';
import { useBlameStatusStore } from '../../state/blameStatus';
import { useSettingsStore } from '../../state/settings';
import { attachBlameAnnotation, type BlameAnnotationHandle } from './blameAnnotation';
import { type BlameLineController, createBlameLineController } from './blameLine';
import { type BlameSourceSpec, blameSourceFor } from './blameSource';
import type { MonacoModule } from './monaco';

type StandaloneEditor = import('monaco-editor').editor.IStandaloneCodeEditor;

export interface InlineBlameAttachParams {
  /**
   * Where blame comes from: a spec, not a source, so a re-attach after `dispose()` builds a fresh
   * one.
   */
  source: BlameSourceSpec;
  /**
   * Absent: no reveal action and the status item shows disabled. `workspaceRepoId` is what
   * `gitTransportFor` leases against.
   */
  reveal?: { gitRepoId: string; workspaceRepoId: string };
  editor: StandaloneEditor;
  mod: MonacoModule;
}

export interface InlineBlameHandle {
  /**
   * Starts blame for this editor: cursor-line controller, status-bar publish, cache reset on edit,
   * inline renderer. No-op if called twice.
   */
  attach(params: InlineBlameAttachParams): void;
  /** Tears down everything `attach()` started; safe when `attach()` never ran. */
  dispose(): void;
}

export function useInlineBlame(): InlineBlameHandle {
  const blameStatusStore = useBlameStatusStore();
  const settingsStore = useSettingsStore();
  let blameHandle: BlameAnnotationHandle | null = null;
  let blameController: BlameLineController | null = null;
  let blameToken: symbol | undefined;
  let stopBlamePublish: (() => void) | undefined;
  let unwatchInlineBlame: (() => void) | null = null;
  let focusSub: { dispose(): void } | undefined;
  let contentSub: { dispose(): void } | undefined;
  let transport: ReturnType<typeof gitTransportFor> | undefined;

  function attach({ source, reveal, editor, mod }: InlineBlameAttachParams): void {
    if (blameController) return;
    // One lease for this mount, shared by the status item and reveal action; whoever leases it
    // disposes it.
    const lease = reveal ? gitTransportFor(reveal.workspaceRepoId) : undefined;
    transport = lease;
    const revealCommit =
      reveal && lease
        ? (sha: string) => {
            void lease.request('graph.revealCommit', { repoId: reveal.gitRepoId, sha });
          }
        : undefined;
    const controller = createBlameLineController({
      source: blameSourceFor(source),
      cursor: editor,
    });
    blameController = controller;

    // Resolved even when `inlineBlame` is off to feed the status bar: the setting governs the
    // inline annotation only.
    function claim(): void {
      blameToken = blameStatusStore.claimBlameStatus(revealCommit ?? null);
      blameStatusStore.publishBlameStatus(blameToken, controller.state.value);
    }
    claim();
    focusSub = editor.onDidFocusEditorText(claim);
    stopBlamePublish = watch(controller.state, (s) => {
      if (blameToken) blameStatusStore.publishBlameStatus(blameToken, s);
    });
    // Working diffs and the Files viewer rewrite their model in place on a refetch: cached lines
    // then name old line numbers.
    contentSub = editor.onDidChangeModelContent(() => controller.invalidate());

    function syncBlameAnnotation(): void {
      if (settingsStore.appearance.inlineBlame && blameController) {
        blameHandle ??= attachBlameAnnotation(mod, editor, blameController, revealCommit);
      } else {
        blameHandle?.dispose();
        blameHandle = null;
      }
    }
    syncBlameAnnotation();
    unwatchInlineBlame = watch(() => settingsStore.appearance.inlineBlame, syncBlameAnnotation);
  }

  function dispose(): void {
    unwatchInlineBlame?.();
    unwatchInlineBlame = null;
    blameHandle?.dispose();
    blameHandle = null;
    focusSub?.dispose();
    focusSub = undefined;
    contentSub?.dispose();
    contentSub = undefined;
    stopBlamePublish?.();
    stopBlamePublish = undefined;
    if (blameToken !== undefined) blameStatusStore.releaseBlameStatus(blameToken);
    blameToken = undefined;
    blameController?.dispose();
    blameController = null;
    transport?.dispose();
    transport = undefined;
  }

  return { attach, dispose };
}
