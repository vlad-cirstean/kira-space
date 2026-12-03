// The tabId -> editor registry. (1) Model lifecycle: a tab switch unmounts the Vue component
// (MainView's `v-if`) but must not lose the loaded buffer, so the editor widget disposes on unmount
// while the model stays cached (monaco.ts modelCache) until the tab closes. (2) The seam the live
// IStandaloneCodeEditor instances, definition/hover providers and gutter decorations attach to.
//
// One entry shape covers a repo-file tab's model/editor and a repo-diff tab's pair, so closeTab's
// single dropResources call has one place to look. editorForTab returns a standalone code editor only.
import { disposeModel } from './monaco';

type StandaloneEditor = import('monaco-editor').editor.IStandaloneCodeEditor;
type StandaloneDiffEditor = import('monaco-editor').editor.IStandaloneDiffEditor;

type CodeViewState = import('monaco-editor').editor.ICodeEditorViewState;
type DiffViewState = import('monaco-editor').editor.IDiffEditorViewState;

/** What a mount read from disk and the model versions that held it afterwards. A later mount asks
 *  the backend to skip a side that still matches, and only while the model is still unedited. */
export interface KnownRead {
  stat?: import('@shared/domain/repo').FileStat;
  headOid?: string;
  versionIds: number[];
}

interface RepoEditorEntry {
  uris: string[];
  editor: StandaloneEditor | StandaloneDiffEditor | null;
  /** Scroll, cursor and folds captured on unmount, so a remount reopens where the user left off. */
  viewState: CodeViewState | DiffViewState | null;
  known: KnownRead | null;
}

const entries = new Map<string, RepoEditorEntry>();

// openRepoCommitDiffTab/openRepoReviewDiffTab keep separate tabs for an identical (path, left,
// right) revision pair. monaco.ts's repoRevisionDiffUris keys models by revision alone, so two such
// tabs share cached model objects. Closing one must not dispose models the other still displays:
// track which open tabs reference each uri and dispose it only when the last one closes.
const tabIdsByUri = new Map<string, Set<string>>();

function addRefs(tabId: string, uris: readonly string[]): void {
  for (const uri of uris) {
    let tabIds = tabIdsByUri.get(uri);
    if (!tabIds) {
      tabIds = new Set();
      tabIdsByUri.set(uri, tabIds);
    }
    tabIds.add(tabId);
  }
}

/** Drops tabId's own reference to each of `uris`, returning only the ones now unreferenced by any
 *  open tab — the sole set actually safe to hand to disposeModel. */
function releaseRefs(tabId: string, uris: readonly string[]): string[] {
  const releasable: string[] = [];
  for (const uri of uris) {
    const tabIds = tabIdsByUri.get(uri);
    if (!tabIds) continue;
    tabIds.delete(tabId);
    if (tabIds.size === 0) {
      tabIdsByUri.delete(uri);
      releasable.push(uri);
    }
  }
  return releasable;
}

/** Called on mount and every remount; replaces any previous entry. Returns true when a view state
 *  saved by the last unmount was restored, so the caller skips its persisted-line reveal. */
export function registerEditor(tabId: string, uri: string, editor: StandaloneEditor): boolean {
  const prior = entries.get(tabId);
  const viewState = prior?.viewState ?? null;
  releaseUnusedPriorRefs(tabId, [uri]);
  addRefs(tabId, [uri]);
  entries.set(tabId, { uris: [uri], editor, viewState, known: prior?.known ?? null });
  if (!viewState) return false;
  editor.restoreViewState(viewState as CodeViewState);
  return true;
}

/** repo-diff's own counterpart to registerEditor — two model uris (HEAD, worktree), one diff
 *  editor widget. */
export function registerDiffEditor(
  tabId: string,
  uris: string[],
  editor: StandaloneDiffEditor,
): void {
  const prior = entries.get(tabId);
  const viewState = prior?.viewState ?? null;
  releaseUnusedPriorRefs(tabId, uris);
  addRefs(tabId, uris);
  entries.set(tabId, { uris, editor, viewState, known: prior?.known ?? null });
  if (viewState) editor.restoreViewState(viewState as DiffViewState);
}

// A remount recomputes identical uris (pure function of the tab's revision pair/path), so this is
// normally a no-op. Defensive: re-registering a tabId against a different uri without a close would
// otherwise never release the stale uri's ref.
function releaseUnusedPriorRefs(tabId: string, nextUris: readonly string[]): void {
  const prior = entries.get(tabId);
  if (!prior) return;
  const stale = prior.uris.filter((uri) => !nextUris.includes(uri));
  for (const uri of releaseRefs(tabId, stale)) disposeModel(uri);
}

/** Records what the current mount read, once its editor is registered. */
export function rememberRead(tabId: string, known: KnownRead): void {
  const entry = entries.get(tabId);
  if (entry) entry.known = known;
}

/** The last read, if every model that held it is still unedited. */
export function knownRead(tabId: string, currentVersionIds: readonly number[]): KnownRead | null {
  const known = entries.get(tabId)?.known;
  if (!known || known.versionIds.length !== currentVersionIds.length) return null;
  return known.versionIds.every((v, i) => v === currentVersionIds[i]) ? known : null;
}

/** Detaches models before dispose: a widget disposed with cached models still attached stays
 *  reachable from them (view model, sash and theme listeners). */
function releaseWidget(entry: RepoEditorEntry): void {
  entry.editor?.setModel(null);
  entry.editor?.dispose();
  entry.editor = null;
}

/** Called on Vue unmount (tab switch, not close): disposes the widget, keeps the uris so
 *  dropResources can still dispose the model(s) if the tab closes while unmounted. */
export function unmountEditor(tabId: string): void {
  const entry = entries.get(tabId);
  if (!entry) return;
  entry.viewState = entry.editor?.saveViewState() ?? entry.viewState;
  releaseWidget(entry);
}

/** state/tabKinds.ts `dropResources(tabId)` hook, the tab is closing. Disposes the live widget and
 *  the cached models no other open tab references (releaseRefs), and forgets the tab. */
export function dropRepoFileTab(tabId: string): void {
  const entry = entries.get(tabId);
  if (!entry) return;
  releaseWidget(entry);
  for (const uri of releaseRefs(tabId, entry.uris)) disposeModel(uri);
  entries.delete(tabId);
}

/** local-file's own dropResources: same body as dropRepoFileTab, named per kind like the others. */
export function dropLocalFileTab(tabId: string): void {
  dropRepoFileTab(tabId);
}

/** repo-diff's dropResources. Same body as dropRepoFileTab, named separately because tabKinds.ts
 *  wires one name per kind. */
export function dropRepoDiffTab(tabId: string): void {
  dropRepoFileTab(tabId);
}

/** repo-multi-diff's dropResources. Several diff editors register under one tab id, keyed
 *  `${tabId}:${path}` (useDiffEditor.ts editorKey), so every entry belonging to this tab is dropped,
 *  not one exact key. */
export function dropRepoMultiDiffTab(tabId: string): void {
  const prefix = `${tabId}:`;
  for (const key of [...entries.keys()]) {
    if (key.startsWith(prefix)) dropRepoFileTab(key);
  }
}

export function editorForTab(tabId: string): StandaloneEditor | undefined {
  const entry = entries.get(tabId);
  if (!entry?.editor) return undefined;
  // A diff editor is never what editorForTab's one caller (C10's future gutter work) means.
  return 'getModifiedEditor' in entry.editor ? undefined : entry.editor;
}
