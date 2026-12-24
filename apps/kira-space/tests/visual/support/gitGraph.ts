// The mocked git transport both the visual and the screenshot specs draw a commit graph from.

const FILES = [
  { kind: 'modified', path: 'src/App.vue' },
  { kind: 'added', path: 'src/components/SearchBox.vue' },
  { kind: 'deleted', path: 'src/legacy/search.ts' },
  { kind: 'modified', path: 'README.md' },
].map((f) => ({ ...f, originalPath: undefined, similarity: undefined }));

export interface GraphWorld {
  repo: { repoId: string; root: string };
  identity: { name: string; email: string; timestamp: number };
  subjects: string[];
  rows: { decoration: unknown[] }[];
  sha: (n: number) => string;
  tag: string;
  body: string;
  trailers: { token: string; value: string }[];
}

/** Parents of row `n` in the ten-commit history: one merge at the top, then a single line. */
export const graphParents = (sha: GraphWorld['sha'], n: number): string[] =>
  n === 0 ? [sha(1), sha(2)] : n === 1 || n === 2 ? [sha(3)] : n < 9 ? [sha(n + 1)] : [];

export function graphMockResults(world: GraphWorld) {
  const { repo, identity, subjects, rows, sha, tag } = world;
  const ref = (
    shortName: string,
    refname: string,
    kind: string,
    objectId: string,
    isHead = false,
  ) => ({
    refname,
    kind,
    shortName,
    objectId,
    peeledObjectId: undefined,
    upstream: undefined,
    track: undefined,
    committerDate: identity.timestamp,
    isHead,
    checkedOutIn: undefined,
    annotation: undefined,
  });
  return {
    'repo.open': {
      kind: 'ok',
      repo: {
        repoId: repo.repoId,
        root: repo.root,
        gitDir: `${repo.root}/.git`,
        commonDir: `${repo.root}/.git`,
        isBare: false,
        isLinkedWorktree: false,
        head: { kind: 'branch', name: 'main' },
      },
    },
    'refs.list': {
      branches: [
        ref('main', 'refs/heads/main', 'branch', sha(0), true),
        ref('feature/search', 'refs/heads/feature/search', 'branch', sha(1)),
      ],
      remoteBranches: [ref('origin/main', 'refs/remotes/origin/main', 'remoteBranch', sha(0))],
      tags: [ref(tag, `refs/tags/${tag}`, 'tag', sha(6))],
      head: { kind: 'branch', name: 'main' },
    },
    'graph.refresh': {},
    'graph.status': { loaded: rows.length, remaining: 0, exhausted: true },
    'status.get': {
      head: { kind: 'branch', name: 'main' },
      upstream: { name: 'origin/main', ahead: 0, behind: 0 },
      counts: { staged: 1, unstaged: 2, untracked: 0, unmerged: 0 },
      isClean: false,
      dirtyPaths: ['src/App.vue', 'README.md', 'src/components/SearchBox.vue'],
      dirtyTruncated: false,
      inProgress: null,
      autoFetch: null,
    },
    'stash.list': { entries: [] },
    'working.detail': { files: FILES.slice(0, 3) },
    'commit.detail': {
      sha: sha(1),
      parents: [sha(3)],
      author: identity,
      committer: identity,
      subject: subjects[1],
      body: world.body,
      trailers: world.trailers,
      signature: { status: 'N', signer: '' },
      // The backend sends every field, whatever the kind.
      decoration: rows[1]?.decoration.map((ref) => ({
        isHead: false,
        index: 0,
        ...(ref as object),
      })),
      parentIndex: 0,
      files: FILES,
    },
  };
}

export function graphViewState(
  repoId: string,
  loadedRows: number,
  columnWidths: { author: number; date: number; graph: number },
  detailWidth: number,
) {
  return {
    version: 8,
    repoId,
    loadedRows,
    detailOpen: false,
    scrollRow: 0,
    selectedSha: null,
    columnWidths,
    dateFormat: 'relative',
    detailWidth,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
    searchOpen: false,
    collapseBranches: false,
  };
}

/** The restored, active commit-graph tab of repo `workspaceId`. */
export function graphTab(id: string, workspaceId: string, viewState: unknown) {
  return {
    id,
    kind: 'repo-graph',
    connectionId: null,
    path: '',
    order: 0,
    active: true,
    workspaceId,
    state: { viewState, reviewSession: null },
  };
}
