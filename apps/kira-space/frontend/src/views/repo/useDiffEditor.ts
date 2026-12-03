// RepoDiffView.vue's content resolution and editor construction, shared with RepoMultiDiffView.vue's per-file sections. Registered under `editorKey` (editors.ts's opaque registry key): a single-file diff passes its tab id; a multi-diff section passes `${tabId}:${path}`, since one tab registers several model pairs.
// Not here: `view.find`/`repo.goToFileFromDiff` registration and review-decorations wiring (attachReviewDecorations), single-active-view concerns RepoDiffView owns; per expanded section the last mounted would shadow the others. Here: inline blame of the modified pane, one controller per diff editor (`useInlineBlame.ts`), the focused section claiming the status bar.

import type { DiffSide, DiffSideRead } from '@shared/domain/repo';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { logWarn } from '@workbench/bridge/log';
import { queryClient } from '@workbench/state/queryClient';
import { type Ref, ref, shallowRef, type WatchStopHandle, watch } from 'vue';
import { reviewWorkingDiffOptions } from '../../ade/v2/review/useReviewWorking';
import { control } from '../../bridge/control';
import { gitCall } from '../../repo/git/gitCall';
import { gitRepoIdFor } from '../../repo/git/hostHandlers';
import { withGitRepoHold } from '../../repo/git/repoHolds';
import { gitTransportFor } from '../../repo/git/transport';
import { openRepoFileTab } from '../../state/repoTabs';
import { useSettingsStore } from '../../state/settings';
import type { BlameSourceSpec } from './blameSource';
import { useDiffLayout } from './diffLayout';
import {
  knownRead,
  registerDiffEditor,
  registerEditor,
  rememberRead,
  unmountEditor,
} from './editors';
import { FULL_COMMIT_ID } from './fileContent';
import { monacoLanguageFor } from './language';
import {
  getOrCreateModel,
  KIRA_EDITOR_THEME,
  loadMonaco,
  type MonacoModule,
  overflowWidgetsContainer,
  peekModel,
  repoDiffUris,
  repoRevisionDiffUris,
} from './monaco';
import { useInlineBlame } from './useInlineBlame';

// `file.read`'s four-way result reshaped into DiffSide, the classification codeWorkspaceReadDiff's two sides use, so the binary/tooLarge/bothMissing branches and Monaco model creation stay one implementation for both diff kinds.
function toDiffSide(result: {
  readonly kind: 'found' | 'missing' | 'binary' | 'tooLarge';
  readonly content?: string;
  readonly bytes?: number;
  readonly limitBytes?: number;
}): DiffSide {
  return {
    kind: result.kind,
    text: result.content ?? '',
    bytes: result.bytes ?? 0,
    limitBytes: result.limitBytes ?? 0,
  };
}

/** A file that exists at the left side and is gone on the right: shown as its old text alone, since
 *  Monaco's diff against an empty side paints a phantom change on both. */
export function isDeletion(diff: { head: DiffSide; worktree: DiffSide }): boolean {
  return diff.head.kind === 'found' && diff.worktree.kind === 'missing';
}

interface DiffSidesLoaded {
  diff: { head: DiffSide; worktree: DiffSide; contentHash?: string };
  gitRepoId: string | undefined;
}

type TextModel = import('monaco-editor').editor.ITextModel;

/** The models a previous mount left behind, for this diff's two sides. */
interface PriorModels {
  head: TextModel;
  worktree: TextModel;
}

function sideFromModel(model: TextModel, extra: Partial<DiffSide>): DiffSide {
  return { kind: 'found', text: model.getValue(), bytes: 0, limitBytes: 0, ...extra };
}

/** A side as read, or the prior model's text when the backend said it had not changed. */
function settleSide(
  side: DiffSideRead,
  model: TextModel | undefined,
  extra: Partial<DiffSide>,
): DiffSide | null {
  if (side.kind !== 'unchanged') return side;
  return model ? sideFromModel(model, extra) : null;
}

// mount()'s content read (HEAD-vs-worktree, or a revision-pinned commit diff), each with its own try/catch plumbing, so mount() only branches on the result.
// `error` is a string, not thrown: mount() sets `state`/`errorMessage` and returns, never unwinding past this call.
async function loadDiffSides(
  repoId: string,
  path: string,
  left: string | null,
  right: string | null,
  reviewBranch: string | undefined,
  workingBranchId: string | undefined,
  prior: PriorModels | undefined,
  editorKey: string,
): Promise<DiffSidesLoaded | { error: string }> {
  if (workingBranchId !== undefined) {
    try {
      const diff = await queryClient.fetchQuery(reviewWorkingDiffOptions(workingBranchId, path));
      return { diff, gitRepoId: undefined };
    } catch (err) {
      return { error: errorText(err) };
    }
  }
  if (left === null) {
    try {
      const known = prior
        ? knownRead(editorKey, [prior.head.getVersionId(), prior.worktree.getVersionId()])
        : null;
      const gate = known?.stat ? { ifStat: known.stat, ifHeadOid: known.headOid } : undefined;
      const diff = await control.codeWorkspaceReadDiff(repoId, path, gate);
      const head = settleSide(diff.head, prior?.head, { oid: known?.headOid });
      const worktree = settleSide(diff.worktree, prior?.worktree, { stat: known?.stat });
      // The gate is only sent with prior models, so an unchanged side always has one to reuse.
      if (!head || !worktree) return { error: t('space.repo.view.repoNotOpen.error') };
      return { diff: { ...diff, head, worktree }, gitRepoId: undefined };
    } catch (err) {
      return { error: errorText(err) };
    }
  }

  const gitRepoId = gitRepoIdFor(repoId);
  if (!gitRepoId || right === null) {
    return { error: t('space.repo.view.repoNotOpen.error') };
  }
  // Both sides are commits, which never change: the models from the last mount are current.
  if (
    prior &&
    reviewBranch === undefined &&
    FULL_COMMIT_ID.test(left) &&
    FULL_COMMIT_ID.test(right)
  ) {
    return {
      diff: { head: sideFromModel(prior.head, {}), worktree: sideFromModel(prior.worktree, {}) },
      gitRepoId,
    };
  }
  try {
    const [leftResult, rightResult, snapshot] = await withGitRepoHold(gitRepoId, () =>
      Promise.all([
        gitCall('file.read', { repoId: gitRepoId, rev: left, path }),
        gitCall('file.read', { repoId: gitRepoId, rev: right, path }),
        reviewBranch === undefined
          ? null
          : gitCall('review.snapshot', { repoId: gitRepoId, branch: reviewBranch, path }),
      ]),
    );
    // A since-review left side is the bytes the reviewer saw, which survive a rewritten branch
    // that made the reviewed commit unreachable.
    const head =
      snapshot?.kind === 'text' && snapshot.text !== null && snapshot.reviewedAtSha === left
        ? toDiffSide({ kind: 'found', content: snapshot.text, bytes: snapshot.text.length })
        : toDiffSide(leftResult);
    return { diff: { head, worktree: toDiffSide(rightResult) }, gitRepoId };
  } catch (err) {
    return { error: errorText(err) };
  }
}

// The diff editor's "go to file": a revision-backed diff resolves the target through the git transport; the plain worktree-vs-HEAD comparison already shows the live file (right === null), so the modified pane is that file and opens directly.
function wireGoToFile(
  modifiedEditor: import('monaco-editor').editor.IStandaloneCodeEditor,
  repoId: string,
  path: string,
  gitRepoId: string | undefined,
  right: string | null,
): () => void {
  return () => {
    const line = modifiedEditor.getPosition()?.lineNumber ?? 1;
    if (gitRepoId === undefined || right === null) {
      openRepoFileTab(repoId, path, { preview: false, reveal: { line } });
      return;
    }
    const targetGitRepoId = gitRepoId;
    const targetRev = right;
    const transport = gitTransportFor(repoId);
    transport
      .request('editor.goToFile', { repoId: targetGitRepoId, rev: targetRev, path, line })
      .then((outcome) => {
        // `liveFile`/`virtualBlob` already opened their own tab (hostHandlers.ts), so the tab switch is the confirmation. `unavailable` has no other signal and this raw editor has no toast channel, so it goes to the console, not dropped silently.
        if (outcome.kind === 'unavailable') {
          logWarn('repo.goToFileFromDiff', `${path} unavailable — ${outcome.reason}`);
        }
      })
      .catch((err: unknown) => {
        logWarn('repo.goToFileFromDiff', 'failed', err);
      })
      .finally(() => transport.dispose());
  };
}

/** Which document the modified pane shows, as a blame source; null when nothing can be blamed. An uncommitted task file blames the task worktree; a pinned `right` blames that revision; `right === null` is the disk file, blamed as the working tree. */
function diffBlameSpec(
  p: Pick<DiffEditorParams, 'path' | 'right' | 'workingBranchId'>,
  gitRepoId: string | undefined,
): BlameSourceSpec | null {
  if (p.workingBranchId !== undefined) {
    return { kind: 'task', branchId: p.workingBranchId, path: p.path, gitRepoId };
  }
  if (gitRepoId === undefined) return null;
  return p.right === null
    ? { kind: 'git', gitRepoId, path: p.path }
    : { kind: 'git', gitRepoId, path: p.path, rev: p.right };
}

type DiffEditorState = 'loading' | 'found' | 'binary' | 'tooLarge' | 'bothMissing' | 'error';

export interface DiffEditorParams {
  /** editors.ts's registry key; see this file's header comment. */
  editorKey: string;
  /** Already resolved from the tab's workspaceId: a missing repository is the caller's error state, not this composable's. */
  repoId: string;
  path: string;
  /** Both null is the HEAD-vs-worktree comparison; a commit diff supplies both (a root commit's left is git's empty-tree sha, never null). */
  left: string | null;
  right: string | null;
  /** Only turns the glyph margin off; the review object and its comment-thread layer stay the caller's concern. */
  review: boolean;
  /** The reviewed branch of a review diff; the left side then comes from `review.snapshot` when
   *  it stored this revision's text. */
  reviewBranch?: string;
  /** An uncommitted file of this task branch's worktree: both sides come from the backend, and
   *  `left`/`right` only key the Monaco models. */
  workingBranchId?: string;
  /** Checked right before the widget is created; a superseded mount (a section collapsed and
   *  re-expanded mid-read) returns false and leaves nothing to dispose. */
  isCurrent?: () => boolean;
}

export interface DiffEditorHandle {
  state: Ref<DiffEditorState>;
  errorMessage: Ref<string>;
  /** Set once mount() reaches 'found'. RepoDiffView.vue's view.find and review-decorations wiring (single-active-view concerns, see the header comment) reach the live editor through it. */
  editor: Ref<import('monaco-editor').editor.IStandaloneDiffEditor | null>;
  /** True when the file is deleted: `codeEditor` shows its old text and `editor` stays null. */
  deleted: Ref<boolean>;
  /** The single read-only editor of a deleted file. */
  codeEditor: Ref<import('monaco-editor').editor.IStandaloneCodeEditor | null>;
  /** Hash of the uncommitted worktree text the models were filled from; the caller keeps it in
   *  step when it rewrites them. Undefined for a diff that is not an uncommitted review read. */
  contentHash: Ref<string | undefined>;
  mount(): Promise<void>;
  /** onUnmounted: disposes the widget only; the models survive in editors.ts (unmountEditor's contract) until dropResources closes the tab. */
  dispose(): void;
  /** A no-op before mount() reaches 'found' or after dispose(). */
  goToFile(): void;
}

// Read-only as in the file viewer: readOnly/domReadOnly block keyboard and paste; renderMarginRevertIcon/renderGutterMenu hide the revert/apply affordances that would let a user write from a widget built for the extension's read-write use.
export function useDiffEditor(
  container: Ref<HTMLElement | null>,
  params: DiffEditorParams,
): DiffEditorHandle {
  const state = ref<DiffEditorState>('loading');
  const errorMessage = ref('');
  const contentHash = ref<string | undefined>();
  const editor = shallowRef<import('monaco-editor').editor.IStandaloneDiffEditor | null>(null);
  const deleted = ref(false);
  const codeEditor = shallowRef<import('monaco-editor').editor.IStandaloneCodeEditor | null>(null);
  let goToFileImpl: (() => void) | null = null;
  let stopLayoutWatch: WatchStopHandle | null = null;
  const blame = useInlineBlame();

  // One read-only editor over the old text; every content line tinted removed. Same model uri as
  // the diff's left side, so a later diff mount of this tab reuses it.
  function mountDeleted(
    mod: MonacoModule,
    host: HTMLElement,
    uri: string,
    text: string,
    language: string,
  ): void {
    const settingsStore = useSettingsStore();
    const model = getOrCreateModel(mod, uri, text, language);
    const created = mod.editor.create(host, {
      theme: KIRA_EDITOR_THEME,
      model,
      readOnly: true,
      domReadOnly: true,
      automaticLayout: true,
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      glyphMargin: false,
      renderValidationDecorations: 'off',
      fontFamily: settingsStore.appearance.fontFamily,
      fontSize: settingsStore.appearance.fontSize,
      fixedOverflowWidgets: true,
      overflowWidgetsDomNode: overflowWidgetsContainer(),
    });
    // A trailing newline leaves an empty last line that was never a removed line.
    const count = model.getLineCount();
    const last = count > 1 && model.getLineLength(count) === 0 ? count - 1 : count;
    created.createDecorationsCollection([
      {
        range: new mod.Range(1, 1, last, model.getLineMaxColumn(last)),
        options: { isWholeLine: true, className: 'kira-diff-line-removed' },
      },
    ]);
    registerEditor(params.editorKey, uri, created);
    codeEditor.value = created;
    deleted.value = true;
    goToFileImpl = null;
  }

  async function mount(): Promise<void> {
    const settingsStore = useSettingsStore();
    const { editorKey, repoId, path, left, right, review, reviewBranch, workingBranchId } = params;
    const mod = await loadMonaco();
    let headUri: import('monaco-editor').Uri;
    let worktreeUri: import('monaco-editor').Uri;
    if (left === null) {
      ({ head: headUri, worktree: worktreeUri } = repoDiffUris(mod, repoId, path));
    } else {
      ({ left: headUri, right: worktreeUri } = repoRevisionDiffUris(
        mod,
        repoId,
        path,
        left,
        // biome-ignore lint/style/noNonNullAssertion: checked alongside left above — both null or both set.
        right!,
      ));
    }
    const priorHead = peekModel(headUri.toString());
    const priorWorktree = peekModel(worktreeUri.toString());
    const loaded = await loadDiffSides(
      repoId,
      path,
      left,
      right,
      reviewBranch,
      workingBranchId,
      priorHead && priorWorktree ? { head: priorHead, worktree: priorWorktree } : undefined,
      editorKey,
    );
    if ('error' in loaded) {
      state.value = 'error';
      errorMessage.value = loaded.error;
      return;
    }
    const { diff, gitRepoId } = loaded;

    if (diff.head.kind === 'binary' || diff.worktree.kind === 'binary') {
      state.value = 'binary';
      return;
    }
    if (diff.head.kind === 'tooLarge' || diff.worktree.kind === 'tooLarge') {
      state.value = 'tooLarge';
      return;
    }
    if (diff.head.kind === 'missing' && diff.worktree.kind === 'missing') {
      state.value = 'bothMissing';
      return;
    }

    const layout = useDiffLayout();
    // Unmounted (tab closed/switched away, or the section collapsed) while the read/import above
    // was in flight.
    if (!container.value || params.isCurrent?.() === false) return;

    const language = monacoLanguageFor(path);
    if (isDeletion(diff)) {
      mountDeleted(mod, container.value, headUri.toString(), diff.head.text, language);
      contentHash.value = diff.contentHash;
      state.value = 'found';
      return;
    }
    const original = getOrCreateModel(mod, headUri.toString(), diff.head.text, language);
    const modified = getOrCreateModel(mod, worktreeUri.toString(), diff.worktree.text, language);
    contentHash.value = diff.contentHash;

    const created = mod.editor.createDiffEditor(container.value, {
      theme: KIRA_EDITOR_THEME,
      readOnly: true,
      domReadOnly: true,
      originalEditable: false,
      renderMarginRevertIcon: false,
      renderGutterMenu: false,
      automaticLayout: true,
      renderSideBySide: layout.value === 'sideBySide',
      // A narrow pane (the review window centre) must not flip to inline.
      useInlineViewWhenSpaceIsLimited: false,
      ignoreTrimWhitespace: false,
      hideUnchangedRegions: {
        enabled: true,
        contextLineCount: 3,
        minimumLineCount: 3,
        revealLineCount: 20,
      },
      // The registered option default and the .d.ts prose disagree, so set explicitly (off: the review marks live in the line numbers and hunk rows) rather than rely on either in a future Monaco bump.
      ...(review ? { glyphMargin: false } : {}),
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      fontFamily: settingsStore.appearance.fontFamily,
      fontSize: settingsStore.appearance.fontSize,
      // Same reasoning as editor/monaco.ts's overflowWidgetsContainer and RepoFileView.vue's plain editor.
      fixedOverflowWidgets: true,
      overflowWidgetsDomNode: overflowWidgetsContainer(),
    });
    // Outside any component scope (mount() is async), so the stop handle is kept for dispose().
    stopLayoutWatch = watch(layout, (value) => {
      created.updateOptions({ renderSideBySide: value === 'sideBySide' });
    });
    created.setModel({ original, modified });
    registerDiffEditor(editorKey, [headUri.toString(), worktreeUri.toString()], created);
    if (left === null && diff.worktree.stat) {
      rememberRead(editorKey, {
        stat: diff.worktree.stat,
        headOid: diff.head.oid,
        versionIds: [original.getVersionId(), modified.getVersionId()],
      });
    }
    editor.value = created;

    // The modified (worktree) pane, never the HEAD pane: it matches the file on disk. IStandaloneDiffEditor has no getAction, so this reaches through to one pane.
    const modifiedEditor = created.getModifiedEditor();
    // Only the modified pane is blamed: the original side is `left` or a review snapshot, and the
    // reader's question is who wrote the new code.
    const blameRepoId = gitRepoIdFor(repoId);
    const blameSource = diffBlameSpec(params, blameRepoId);
    if (blameSource) {
      blame.attach({
        source: blameSource,
        reveal: blameRepoId ? { gitRepoId: blameRepoId, workspaceRepoId: repoId } : undefined,
        editor: modifiedEditor,
        mod,
      });
    }
    // The worktree file is not in the repo's main checkout, which is what the opener would show.
    goToFileImpl =
      workingBranchId === undefined
        ? wireGoToFile(modifiedEditor, repoId, path, gitRepoId, right)
        : null;

    state.value = 'found';
  }

  function dispose(): void {
    blame.dispose();
    goToFileImpl = null;
    stopLayoutWatch?.();
    stopLayoutWatch = null;
    editor.value = null;
    codeEditor.value = null;
    deleted.value = false;
    unmountEditor(params.editorKey);
  }

  function goToFile(): void {
    goToFileImpl?.();
  }

  return {
    state,
    errorMessage,
    editor,
    deleted,
    codeEditor,
    contentHash,
    mount,
    dispose,
    goToFile,
  };
}
