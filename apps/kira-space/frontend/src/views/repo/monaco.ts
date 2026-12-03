// URI/model-cache machinery for the repo workspace. The engine-generic bootstrap (`loadMonaco`, `MonacoModule`, theme) is re-exported from `@workbench/editor/monaco`.
export {
  KIRA_EDITOR_THEME,
  loadMonaco,
  type MonacoModule,
  overflowWidgetsContainer,
} from '@workbench/editor/monaco';

import type { MonacoModule } from '@workbench/editor/monaco';

// One model per open file tab, keyed by a stable `kira-repo://<repoId>/<path>` URI, disposed through the tab kind's dropResources hook (closeTab calls it for every kind), so disposal needs no new lifecycle.
const modelCache = new Map<string, import('monaco-editor').editor.ITextModel>();

// Built with `Uri.from`, not string interpolation: a path with a space, '#', '?' or '%' does not survive a template-literal round trip, while `Uri.from` escapes correctly and `uri.authority`/`uri.path` give the decoded values back.
function repoFileUriObject(
  mod: MonacoModule,
  repoId: string,
  path: string,
): import('monaco-editor').Uri {
  return mod.Uri.from({ scheme: 'kira-repo', authority: repoId, path: `/${path}` });
}

export function repoFileUri(mod: MonacoModule, repoId: string, path: string): string {
  return repoFileUriObject(mod, repoId, path).toString();
}

// A file of a task branch's worktree: keyed by branch id, never by repo, so two tasks on one repo
// never share a model.
export function taskFileUri(mod: MonacoModule, branchId: string, path: string): string {
  return mod.Uri.from({ scheme: 'kira-task', authority: branchId, path: `/${path}` }).toString();
}

// An externally opened file outside any repository: its absolute path under the file scheme.
export function localFileUri(mod: MonacoModule, path: string): string {
  return mod.Uri.file(path).toString();
}

// A repo-file tab pinned to a revision (`repoFileTabStateSchema.rev`), keyed by `rev` as repoRevisionDiffUris keys its sides, so a historical read of `path` never collides with the live worktree model at repoFileUri's URI.
export function repoRevisionFileUri(
  mod: MonacoModule,
  repoId: string,
  path: string,
  rev: string,
): string {
  return mod.Uri.from({
    scheme: 'kira-repo',
    authority: repoId,
    path: `/${path}`,
    query: `rev=${rev}`,
  }).toString();
}

// repoDiffUris/repoRevisionDiffUris build the same two Uri.from calls, differing only in query strings; shared here, keyed positionally since the callers return differently-named pairs (head/worktree vs left/right).
function repoUriPair(
  mod: MonacoModule,
  repoId: string,
  path: string,
  queryA: string,
  queryB: string,
): [import('monaco-editor').Uri, import('monaco-editor').Uri] {
  return [
    mod.Uri.from({ scheme: 'kira-repo', authority: repoId, path: `/${path}`, query: queryA }),
    mod.Uri.from({ scheme: 'kira-repo', authority: repoId, path: `/${path}`, query: queryB }),
  ];
}

// The diff editor's two sides share one scheme with the file viewer (so navigation's one selector covers both) but need distinct model identities; `query` tells them apart without a second scheme.
export function repoDiffUris(
  mod: MonacoModule,
  repoId: string,
  path: string,
): { head: import('monaco-editor').Uri; worktree: import('monaco-editor').Uri } {
  const [head, worktree] = repoUriPair(mod, repoId, path, 'side=head', 'side=worktree');
  return { head, worktree };
}

// A commit diff's two sides are keyed by revision, not "head"/"worktree": two commits' diffs of one path must never collide on one cached model (getOrCreateModel returns whatever is cached at a URI, ignoring the text it was just handed).
// `left`/`right` are the tab's revision-pair fields: a commit sha, or for a root commit the empty-tree sha.
export function repoRevisionDiffUris(
  mod: MonacoModule,
  repoId: string,
  path: string,
  left: string,
  right: string,
): { left: import('monaco-editor').Uri; right: import('monaco-editor').Uri } {
  const [leftUri, rightUri] = repoUriPair(mod, repoId, path, `rev=${left}`, `rev=${right}`);
  return { left: leftUri, right: rightUri };
}

/** The cached, live model at `uri`, if any; never creates one. */
export function peekModel(uri: string): import('monaco-editor').editor.ITextModel | undefined {
  const model = modelCache.get(uri);
  return model && !model.isDisposed() ? model : undefined;
}

export function getOrCreateModel(
  mod: MonacoModule,
  uri: string,
  text: string,
  language: string,
): import('monaco-editor').editor.ITextModel {
  const existing = modelCache.get(uri);
  if (existing && !existing.isDisposed()) {
    // A cached model can outlive an external change (a `git pull`), so reopening a URI must not return stale content.
    // setValue touches the model only when content differs.
    if (existing.getValue() !== text) existing.setValue(text);
    return existing;
  }
  const model = mod.editor.createModel(text, language, mod.Uri.parse(uri));
  modelCache.set(uri, model);
  return model;
}

export function disposeModel(uri: string): void {
  const model = modelCache.get(uri);
  if (!model) return;
  modelCache.delete(uri);
  if (!model.isDisposed()) model.dispose();
}
