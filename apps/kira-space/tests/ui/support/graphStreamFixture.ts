import { buildPackedChunk } from '@kira/git-core/testing/packedChunk';
import type { PackedCommitChunk } from '@kira/git-ipc';
import { encodeStreamPayload } from '@kira/git-ipc/codec';

// gitStreamMock.ts answers only unary req/res, but `graph.stream` opens a `t: 'open'` stream pushing binary `t: 'chunk'` frames, which cannot cross `page.evaluate`'s JSON-only boundary.
// This file FlatBuffers-encodes in Node with the real codec and passes JSON-safe fields plus one base64 blob; gitStreamMock.ts builds the blob frame, since only there do the request's `id`/`version` exist.

const WIDEST_SAMPLE_TIMESTAMP = Date.UTC(2024, 11, 30, 22, 48) / 1000;

/** A single-commit, zero-parent `PackedCommitChunk` at row 0, as `@kira/git-core/testing/packedChunk` builds. */
export function buildOneCommitChunk(sha: string, subject: string): PackedCommitChunk {
  return buildPackedChunk([{ sha, subject }]);
}

// Rows arrive in topo order (a parent's row index exceeds its child's), not display order; see fakeGraphHost.ts.
function multiBranchSha(row: number): string {
  return (row + 1).toString(16).padStart(2, '0').repeat(20);
}

export const MULTI_BRANCH_ROW_COUNT = 10;
export const MULTI_BRANCH_SHAS = {
  featureNewerTip: multiBranchSha(0),
  featureNewerOldest: multiBranchSha(4),
  featureOlderTip: multiBranchSha(5),
  featureOlderOldest: multiBranchSha(6),
  mainTip: multiBranchSha(7),
  mainRoot: multiBranchSha(9),
} as const;
export const MULTI_BRANCH_FEATURE_NEWER_NAME = 'feature-newer';
export const MULTI_BRANCH_FEATURE_OLDER_NAME = 'feature-older';
export const MULTI_BRANCH_FEATURE_NEWER_HIDDEN_COUNT = 4; // F1, F2, F3, F4 — hidden once collapsed

const MULTI_BRANCH_SUBJECTS = [
  'feature-newer tip (F0)',
  'feature-newer F1',
  'feature-newer F2',
  'feature-newer F3',
  'feature-newer oldest (F4)',
  'feature-older tip (G0)',
  'feature-older oldest (G1)',
  'main tip (M0)',
  'main M1',
  'main root (M2)',
] as const;

/** Row `i`'s own parent, by row — `undefined` for the root (`M2`, row 9). */
const MULTI_BRANCH_PARENT_ROW: readonly (number | undefined)[] = [
  1,
  2,
  3,
  4,
  8,
  6,
  9,
  8,
  9,
  undefined,
];

/** The whole multi-branch fixture as one `PackedCommitChunk`, so one `graph.stream` chunk suffices. */
export function buildMultiBranchChunk(): PackedCommitChunk {
  const rows = MULTI_BRANCH_SUBJECTS.map((subject, row) => {
    const parentRow = MULTI_BRANCH_PARENT_ROW[row];
    return {
      sha: multiBranchSha(row),
      subject,
      parents: parentRow !== undefined ? [multiBranchSha(parentRow)] : [],
    };
  });
  return buildPackedChunk(rows);
}

const MULTI_BRANCH_COMMITTER_DATE_NEWER = WIDEST_SAMPLE_TIMESTAMP + 2000;
const MULTI_BRANCH_COMMITTER_DATE_OLDER = WIDEST_SAMPLE_TIMESTAMP + 1000;

/** `refs.list` result for `extraResults`: `main` (HEAD) plus two feature branches at distinct `committerDate`s,
 *  so `App.vue`'s `buildGraphTips` sorts feature-newer first. */
export function buildMultiBranchRefsList(): unknown {
  return {
    branches: [
      {
        refname: 'refs/heads/main',
        kind: 'branch',
        shortName: 'main',
        objectId: MULTI_BRANCH_SHAS.mainTip,
        peeledObjectId: undefined,
        upstream: undefined,
        track: undefined,
        committerDate: WIDEST_SAMPLE_TIMESTAMP,
        isHead: true,
        checkedOutIn: undefined,
        annotation: undefined,
      },
      {
        refname: `refs/heads/${MULTI_BRANCH_FEATURE_NEWER_NAME}`,
        kind: 'branch',
        shortName: MULTI_BRANCH_FEATURE_NEWER_NAME,
        objectId: MULTI_BRANCH_SHAS.featureNewerTip,
        peeledObjectId: undefined,
        upstream: undefined,
        track: undefined,
        committerDate: MULTI_BRANCH_COMMITTER_DATE_NEWER,
        isHead: false,
        checkedOutIn: undefined,
        annotation: undefined,
      },
      {
        refname: `refs/heads/${MULTI_BRANCH_FEATURE_OLDER_NAME}`,
        kind: 'branch',
        shortName: MULTI_BRANCH_FEATURE_OLDER_NAME,
        objectId: MULTI_BRANCH_SHAS.featureOlderTip,
        peeledObjectId: undefined,
        upstream: undefined,
        track: undefined,
        committerDate: MULTI_BRANCH_COMMITTER_DATE_OLDER,
        isHead: false,
        checkedOutIn: undefined,
        annotation: undefined,
      },
    ],
    remoteBranches: [],
    tags: [],
    head: { kind: 'branch', name: 'main' },
  };
}

/** One `graph.stream` chunk split for `page.evaluate`'s JSON-only boundary: `meta` is the scalar fields, `blob` the base64 `commits.d`;
 *  gitStreamMock.ts reassembles them with the request's `id`/`version` into a blob frame. */
export interface GraphStreamChunkFixture {
  readonly meta: {
    readonly repoId: string;
    readonly seq: number;
    readonly from: number;
    readonly to: number;
    readonly source: 'git' | 'cache';
    readonly remaining: number;
    readonly exhausted: boolean;
    readonly commitsFb: string;
  };
  readonly blob: string;
}

/** One `graph.stream` chunk fixture for `installGitStreamMock`'s `graphStreamChunks`. */
export function buildGraphStreamChunk(
  repoId: string,
  seq: number,
  commits: PackedCommitChunk,
  options: { readonly exhausted?: boolean; readonly remaining?: number } = {},
): GraphStreamChunkFixture {
  const encoded = encodeStreamPayload('graph.stream', {
    repoId,
    seq,
    from: commits.from,
    to: commits.to,
    source: 'git',
    remaining: options.remaining ?? (options.exhausted === false ? 1 : 0),
    exhausted: options.exhausted !== false,
    commits,
  }) as {
    repoId: string;
    seq: number;
    from: number;
    to: number;
    source: 'git' | 'cache';
    remaining: number;
    exhausted: boolean;
    commits: { $fb: string; d: ArrayBuffer };
  };
  return {
    meta: {
      repoId: encoded.repoId,
      seq: encoded.seq,
      from: encoded.from,
      to: encoded.to,
      source: encoded.source,
      remaining: encoded.remaining,
      exhausted: encoded.exhausted,
      commitsFb: encoded.commits.$fb,
    },
    blob: Buffer.from(encoded.commits.d).toString('base64'),
  };
}

// Fork-interleave history in `git log --date-order` order (backend `TestGraphForkInterleaveDateOrder`).
export const FORK_INTERLEAVE_SUBJECTS = [
  'f3',
  'm6',
  'm5',
  'm4',
  'm3',
  'm2',
  'x2',
  'f2',
  'x1',
  'f1',
  'm1',
  'm0',
] as const;

/** Display order the plan wants for `FORK_INTERLEAVE_SUBJECTS`. */
export const FORK_INTERLEAVE_DISPLAY_SUBJECTS = [
  'f3',
  'm6',
  'm5',
  'm4',
  'm3',
  'm2',
  'x2',
  'x1',
  'f2',
  'f1',
  'm1',
  'm0',
] as const;

const FORK_INTERLEAVE_PARENT_ROWS: readonly (readonly number[])[] = [
  [7],
  [2],
  [3],
  [4],
  [5],
  [10],
  [8],
  [9],
  [10],
  [10],
  [11],
  [],
];

export function buildForkInterleaveChunk(): PackedCommitChunk {
  return buildPackedChunk(
    FORK_INTERLEAVE_SUBJECTS.map((subject, row) => ({
      sha: multiBranchSha(row),
      subject,
      parents: FORK_INTERLEAVE_PARENT_ROWS[row].map(multiBranchSha),
    })),
  );
}

export function buildForkInterleaveRefsList(): unknown {
  const branch = (name: string, row: number, committerDate: number, isHead: boolean) => ({
    refname: `refs/heads/${name}`,
    kind: 'branch',
    shortName: name,
    objectId: multiBranchSha(row),
    peeledObjectId: undefined,
    upstream: undefined,
    track: undefined,
    committerDate,
    isHead,
    checkedOutIn: undefined,
    annotation: undefined,
  });
  return {
    branches: [
      branch('main', 1, WIDEST_SAMPLE_TIMESTAMP, true),
      branch('feat', 0, WIDEST_SAMPLE_TIMESTAMP + 2000, false),
      branch('fix', 6, WIDEST_SAMPLE_TIMESTAMP + 1000, false),
    ],
    remoteBranches: [],
    tags: [],
    head: { kind: 'branch', name: 'main' },
  };
}
