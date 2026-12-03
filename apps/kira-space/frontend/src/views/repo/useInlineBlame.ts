// A "fat" mount-time block owning real Vue lifecycle (two watches plus a status-bar publish
// subscription): extracted as a composable, not a plain function, because it owns that lifetime
// itself — `attach()` starts it, `dispose()` tears it down, mirroring the original inline
// create-then-cleanup pairing exactly. Callers: `RepoFileView.vue` (dispose from its teardown, and
// around edit mode), `useDiffEditor.ts` (one per diff editor, so one per multi-diff section) and
// `AdeFileViewer.vue` (the task Files viewer).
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
  /** Where blame comes from. A spec, not a source: a re-attach after `dispose()` builds a fresh one. */
  source: BlameSourceSpec;
  /** Absent: no reveal action and the status item shows disabled (the window has no graph or no
   *  git repo id). `workspaceRepoId` is what `gitTransportFor` leases against. */
  reveal?: { gitRepoId: string; workspaceRepoId: string };
  editor: StandaloneEditor;
  mod: MonacoModule;
}

export interface InlineBlameHandle {
  /** Starts blame resolution for this editor: the cursor-line controller (`blameLine.ts`), the
   *  status-bar publish subscription (claimed on attach and again whenever the editor takes focus:
   *  the focused editor owns the status bar), a cache reset on model content change, and the inline
   *  decoration renderer toggled live off `settingsStore.appearance.inlineBlame` (the setting
   *  governs the renderer only; resolution and the status-bar publish run regardless). A no-op if
   *  called more than once without an intervening `dispose()`. */
  attach(params: InlineBlameAttachParams): void;
  /** Tears down everything `attach()` started — safe to call even when `attach()` never ran. */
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
    // 7d (moved, P76 §4/§5.3): one lease for this mount, shared by the status item and the
    // annotation's reveal action — the controller has no transport of its own, so whoever leases
    // it disposes it.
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

    // P76 §5.3: resolved even when `inlineBlame` is off, to feed the status bar — the setting
    // governs the inline annotation only, never blame resolution itself.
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
