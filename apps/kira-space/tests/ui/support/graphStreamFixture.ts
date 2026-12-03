import { buildPackedChunk } from '@kira/git-core/testing/packedChunk';
import type { PackedCommitChunk } from '@kira/git-ipc';
import { encodeStreamPayload } from '@kira/git-ipc/codec';

// `gitStreamMock.ts` flags `graph.stream` as a known gap: its `resultByMethod` dict answers only a plain unary `req`/`res`,
// while `graph.stream` opens as a `t: 'open'` stream and pushes `t: 'chunk'` frames carrying one binary payload (the packed
// commit rows, FlatBuffers-encoded by `graphChunkCodec.ts`'s `toWire`, wrapped by `encodeStreamPayload`). That payload cannot
// cross `page.evaluate`'s JSON-only argument boundary, so this file does the FlatBuffers encoding in Node (reusing the real
// codec rather than hand-rolling a second copy of `toWire`'s wire format) and hands `installGitStreamMock` the JSON-safe scalar
// fields plus the one binary blob (base64) separately. `gitStreamMock.ts` assembles the blob frame
// (`0x00 | uint32BE headerLen | headerJSON | blob…`, `blobFrame.ts`'s layout, run in the direction the real client never
// needs: it never sends one), since only there does the request's runtime `id`/`version` exist to fill in the header.

const WIDEST_SAMPLE_TIMESTAMP = Date.UTC(2024, 11, 30, 22, 48) / 1000;

/** A single-commit, zero-parent `PackedCommitChunk` at row 0 — the shared
 *  `@kira/git-core/testing/packedChunk` builds the same shape (P107 I2-27). */
export function buildOneCommitChunk(sha: string, subject: string): PackedCommitChunk {
  return buildPackedChunk([{ sha, subject }]);
}

// A multi-branch fixture — `fakeGraphHost.ts`'s own `buildBranchOrderChunk` (the VS
// Code interaction suite's analogous fixture) builds the same table via the shared
// `@kira/git-core/testing/packedChunk` builder. Same shape: `main` (HEAD, 3 commits) plus two
// feature branches forked off it at different depths, one long enough to collapse (n >
// MIN_COLLAPSIBLE = 3), one not. Store rows arrive in topo order (a parent's row index is always
// strictly greater than its child's), not display order — see `fakeGraphHost.ts`'s own doc
// comment for the full row/parent table this mirrors.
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

/** The whole multi-branch fixture as one `PackedCommitChunk` — every parent link resolves within
 *  this single chunk, so one `graph.stream` chunk (`buildGraphStreamChunk` below) is enough. */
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

/** `refs.list`'s own result shape (`gitStreamMock.ts`'s `extraResults` — a plain `result` object,
 *  unlike `fakeGraphHost.ts`'s own `wrap()`-ed response), for `installGitStreamMock`'s
 *  `extraResults` option. `main` (HEAD) plus the two feature branches at distinct
 *  `committerDate`s so `App.vue`'s `buildGraphTips` sorts feature-newer ahead of feature-older,
 *  newest tip first. */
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

/** One `graph.stream` chunk, split for the trip through `page.evaluate`'s JSON-only argument
 *  boundary: `meta` is every scalar chunk field plus `commits.$fb` (JSON-safe, unchanged), `blob`
 *  is the one real `ArrayBuffer` (`commits.d`, base64) — `gitStreamMock.ts` reassembles the two
 *  plus the request's own runtime `id`/`version` (unknowable here, chosen by the client's own
 *  counter) into a real blob frame in-page, `blobFrame.ts`'s own layout run in reverse. */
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

/** Builds one `graph.stream` chunk fixture, ready for `installGitStreamMock`'s
 *  `graphStreamChunks` option. */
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

// Fork-interleave fixture: the backend flow test's `TestGraphForkInterleaveDateOrder` history in
// `git log --date-order` order. `feat` (f1..f3) and `fix` (x1, x2) fork from m1 and interleave;
// the plan makes `fix` contiguous at that spot. HEAD is `main`.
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
