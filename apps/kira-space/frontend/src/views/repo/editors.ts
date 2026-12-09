// Editor registry by tabId. Unmount disposes the widget; the model stays cached until the tab
// closes, so a tab switch keeps the buffer.
import { disposeModel } from './monaco';

type StandaloneEditor = import('monaco-editor').editor.IStandaloneCodeEditor;
type StandaloneDiffEditor = import('monaco-editor').editor.IStandaloneDiffEditor;

type CodeViewState = import('monaco-editor').editor.ICodeEditorViewState;
type DiffViewState = import('monaco-editor').editor.IDiffEditorViewState;

/**
 * What a mount read from disk and the model versions holding it: a later mount skips a matching
 * side only while unedited.
 */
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

// Diff tabs with one (path, left, right) pair share models (`repoRevisionDiffUris` keys by
// revision): dispose a uri on its last close.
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

/**
 * Drops tabId's reference to each of `uris`, returning those no open tab references: the only ones
 * safe for disposeModel.
 */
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

/**
 * Called on mount and remount; replaces any previous entry. Returns true when saved view state was
 * restored, so the caller skips its line reveal.
 */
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

/** repo-diff's counterpart to registerEditor: two model uris, one diff editor widget. */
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

// A remount recomputes identical uris, so this is normally a no-op; a different uri without a close
// would never release the stale ref.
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

/**
 * Detaches models before dispose: a widget disposed with models attached stays reachable from them
 * (listeners).
 */
function releaseWidget(entry: RepoEditorEntry): void {
  entry.editor?.setModel(null);
  entry.editor?.dispose();
  entry.editor = null;
}

/**
 * Called on Vue unmount (tab switch): disposes the widget, keeps the uris so dropResources can
 * dispose the models if the tab closes unmounted.
 */
export function unmountEditor(tabId: string): void {
  const entry = entries.get(tabId);
  if (!entry) return;
  entry.viewState = entry.editor?.saveViewState() ?? entry.viewState;
  releaseWidget(entry);
}

/**
 * `dropResources(tabId)` hook: disposes the live widget and cached models no other tab references,
 * and forgets the tab.
 */
export function dropRepoFileTab(tabId: string): void {
  const entry = entries.get(tabId);
  if (!entry) return;
  releaseWidget(entry);
  for (const uri of releaseRefs(tabId, entry.uris)) disposeModel(uri);
  entries.delete(tabId);
}

/** Whether tabId's view is mounted, so its widget is live. */
export function hasLiveEditor(tabId: string): boolean {
  return entries.get(tabId)?.editor != null;
}

/** Drops the cached models of an unmounted tab: a remount reads the disk, not a stale draft. */
export function discardTabModels(tabId: string): void {
  const entry = entries.get(tabId);
  if (!entry) return;
  for (const uri of entry.uris) disposeModel(uri);
  entry.known = null;
}

/** local-file's dropResources: same body as dropRepoFileTab. */
export function dropLocalFileTab(tabId: string): void {
  dropRepoFileTab(tabId);
}

/**
 * repo-diff's dropResources: same body, named separately since tabKinds.ts wires one name per kind.
 */
export function dropRepoDiffTab(tabId: string): void {
  dropRepoFileTab(tabId);
}

/**
 * repo-multi-diff's dropResources: several diff editors register under `${tabId}:${path}`, so drop
 * every entry of this tab.
 */
export function dropRepoMultiDiffTab(tabId: string): void {
  const prefix = `${tabId}:`;
  for (const key of [...entries.keys()]) {
    if (key.startsWith(prefix)) dropRepoFileTab(key);
  }
}

export function editorForTab(tabId: string): StandaloneEditor | undefined {
  const entry = entries.get(tabId);
  if (!entry?.editor) return undefined;
  // A diff editor is never what editorForTab's one caller means.
  return 'getModifiedEditor' in entry.editor ? undefined : entry.editor;
}
