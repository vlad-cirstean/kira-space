import { grpcRequestTabStateSchema } from '@shared/domain/grpc';
import { httpRequestTabStateSchema } from '@shared/domain/http';
import {
  SQS_DEFAULT_VISIBILITY_TIMEOUT_SECONDS,
  SQS_MAX_VISIBILITY_TIMEOUT_SECONDS,
  SQS_MIN_VISIBILITY_TIMEOUT_SECONDS,
} from '@shared/domain/streamFilter';
import {
  type PageSize,
  pageSizeSchema,
  scriptRunTabStateSchema,
  sortSpecSchema,
  type TabScope,
  tabRecordBase,
  terminalTabStateSchema,
} from '@shared/domain/tabs';
import { z } from 'zod';

// Repository module tab kinds, plus the shared `terminal` and `script-run`.
const spaceTabKindSchema = /*#__PURE__*/ z.enum([
  'repo-graph',
  'repo-file',
  'local-file',
  'repo-diff',
  'repo-multi-diff',
  'terminal',
  'script-run',
]);
export type SpaceTabKind = z.infer<typeof spaceTabKindSchema>;

export const SPACE_RENDERABLE_TAB_KINDS: readonly SpaceTabKind[] = [
  'repo-graph',
  'repo-file',
  'local-file',
  'repo-diff',
  'repo-multi-diff',
  'terminal',
  'script-run',
];

export const SPACE_TAB_KIND_MODE: Record<SpaceTabKind, TabScope> = {
  'repo-graph': 'repo',
  'repo-file': 'repo',
  'local-file': 'repo',
  'repo-diff': 'repo',
  'repo-multi-diff': 'repo',
  terminal: 'repo',
  'script-run': 'repo',
};

// The pinned, unclosable first tab of every repo workspace: the git graph. `viewState` passes
// git-ui's `PersistedViewState` through. `reviewSession` is the review sidebar's resume point.
export const repoGraphTabStateSchema = /*#__PURE__*/ z.object({
  viewState: z.unknown().nullable().default(null),
  reviewSession: z.unknown().nullable().default(null),
});
export type RepoGraphTabState = z.infer<typeof repoGraphTabStateSchema>;

// revealLine is the only thing remembered across a restore. Non-null `rev` shows `path` at that
// revision, read-only, via `file.read`.
export const repoFileTabStateSchema = /*#__PURE__*/ z.object({
  revealLine: z.number().int().min(1).nullable().default(null),
  markdownReading: z.boolean().default(false),
  rev: z.string().nullable().default(null),
});
export type RepoFileTabState = z.infer<typeof repoFileTabStateSchema>;

// An externally opened file outside any imported repository: `path` is absolute, the tab lives in
// GENERAL_WORKSPACE. No `rev`, no blame.
export const localFileTabStateSchema = /*#__PURE__*/ z.object({
  revealLine: z.number().int().min(1).nullable().default(null),
  markdownReading: z.boolean().default(false),
});
export type LocalFileTabState = z.infer<typeof localFileTabStateSchema>;

// A review diff's target: the branch, its tip at open time, and the left side's label. Others want
// the derived `ReviewRef`.
const reviewRefSchema = /*#__PURE__*/ z.object({
  branch: z.string(),
  branchTip: z.string(),
  leftLabel: z.string(),
});
export type ReviewRef = z.infer<typeof reviewRefSchema>;

// A diff tab: both null is HEAD-vs-worktree; a commit diff reads `left`/`right` as revisions.
// `review` adds the comment layer.
export const repoDiffTabStateSchema = /*#__PURE__*/ z.object({
  left: z.string().nullable().default(null),
  right: z.string().nullable().default(null),
  leftLabel: z.string().nullable().default(null),
  rightLabel: z.string().nullable().default(null),
  review: reviewRefSchema.nullable().default(null),
  // Uncommitted file of a task branch's worktree: `left`/`right` only key the Monaco models;
  // content comes from AdeTaskService.ReviewWorkingDiff.
  working: /*#__PURE__*/ z.object({ branchId: z.string() }).nullable().default(null),
});
export type RepoDiffTabState = z.infer<typeof repoDiffTabStateSchema>;

// One commit's changed-file set in one tab; `files` is the commit's order, captured at open.
export const repoMultiDiffTabStateSchema = /*#__PURE__*/ z.object({
  left: z.string(),
  right: z.string(),
  leftLabel: z.string(),
  rightLabel: z.string(),
  files: /*#__PURE__*/ z.array(z.string()).default([]),
  review: reviewRefSchema.nullable().default(null),
});
export type RepoMultiDiffTabState = z.infer<typeof repoMultiDiffTabStateSchema>;

// The database and API modules' tab kinds; shared `terminal` and `script-run` live above.
const studioTabKindSchema = /*#__PURE__*/ z.enum([
  'data',
  'definition',
  'document',
  'keyvalue',
  'stream',
  'console',
  'browse',
  // First Api-mode kind; four vocabularies join it: this, STUDIO_TAB_KIND_MODE below and Go's
  // model.RenderableTabKinds.
  'http-request',
  // Second 'api' kind: a protocol and a surface, named like 'http-request'.
  'grpc-request',
  // The environments editor: one global tab, opened in whichever module is visible.
  'environments-editor',
]);
export type StudioTabKind = z.infer<typeof studioTabKindSchema>;

// Mode is a total function of kind, with no mode column: 'http-request' and 'grpc-request' map to
// 'api', the rest to 'studio'.
export const STUDIO_TAB_KIND_MODE: Record<StudioTabKind, TabScope> = {
  data: 'studio',
  definition: 'studio',
  console: 'studio',
  document: 'studio',
  keyvalue: 'studio',
  stream: 'studio',
  browse: 'studio',
  'http-request': 'api',
  'grpc-request': 'api',
  'environments-editor': 'api',
};

// Every field defaulted, so a row missing a field still passes safeParse.
export const dataTabStateSchema = /*#__PURE__*/ z.object({
  pageSize: pageSizeSchema.default(100),
  pageIndex: z.number().int().min(0).default(0), // what the pager shows
  filter: z.string().nullable().default(null),
  sort: sortSpecSchema.nullable().default(null),
  projection: /*#__PURE__*/ z.array(z.string()).nullable().default(null),
  columnWidths: /*#__PURE__*/ z.record(z.string(), z.number()).default({}),
  columnOrder: /*#__PURE__*/ z.array(z.string()).nullable().default(null),
  scrollTop: z.number().default(0),
  scrollLeft: z.number().default(0),
});
export type DataTabState = z.infer<typeof dataTabStateSchema>;

// Which pane the tab last showed; `.default('structure')` keeps tabs saved under the old `{}` shape
// restorable.
export const definitionTabStateSchema = /*#__PURE__*/ z.object({
  pane: /*#__PURE__*/ z.enum(['structure', 'source']).default('structure'),
});
export type DefinitionTabState = z.infer<typeof definitionTabStateSchema>;

// Only the editor's text is session state. `newResultSet`: a run appends a result set (stacking) or
// replaces the current one.
export const consoleTabStateSchema = /*#__PURE__*/ z.object({
  text: z.string(),
  newResultSet: z.boolean().default(true),
});
export type ConsoleTabState = z.infer<typeof consoleTabStateSchema>;

// Session state: per-_id expand/collapse, search text, and the sort, projection and pageSize its
// controls set.
export const documentTabStateSchema = /*#__PURE__*/ z.object({
  expanded: /*#__PURE__*/ z.record(z.string(), z.boolean()),
  search: z.string(),
  sort: sortSpecSchema.nullable().default(null),
  projection: /*#__PURE__*/ z.array(z.string()).nullable().default(null),
  pageSize: pageSizeSchema.default(100),
  pageIndex: z.number().int().min(0).default(0),
});
export type DocumentTabState = z.infer<typeof documentTabStateSchema>;

// `pageIndex` is the offset fallback's position: a redis list key has no id/cursor token.
export const keyValueTabStateSchema = /*#__PURE__*/ z.object({
  pageIndex: z.number().int().min(0),
  pageSize: pageSizeSchema.default(100),
});
export type KeyValueTabState = z.infer<typeof keyValueTabStateSchema>;

// Read-only view: no edit memory, no offset position.
export const streamTabStateSchema = /*#__PURE__*/ z.object({
  pageSize: pageSizeSchema.default(100),
  offsetFilter: z.string().nullable().default(null),
  partitions: /*#__PURE__*/ z.array(z.number().int()).default([]),
  timestampFilter: z.string().nullable().default(null),
  columnWidths: /*#__PURE__*/ z.record(z.string(), z.number()).default({}),
  // Read-only SQS poll hide time; unused by Kafka (shared schema).
  sqsVisibilityTimeoutSeconds: z
    .number()
    .int()
    .min(SQS_MIN_VISIBILITY_TIMEOUT_SECONDS)
    .max(SQS_MAX_VISIBILITY_TIMEOUT_SECONDS)
    .catch(SQS_DEFAULT_VISIBILITY_TIMEOUT_SECONDS),
});
export type StreamTabState = z.infer<typeof streamTabStateSchema>;

// A Browse tab's identity is its container; the shown level is session state. `''` means the tab's
// own `path`.
export const browseTabStateSchema = /*#__PURE__*/ z.object({
  levelPath: z.string().default(''),
  /** Split list-pane width in px; `0` is the default. */
  listWidth: z.number().default(0),
});
export type BrowseTabState = z.infer<typeof browseTabStateSchema>;

// The environments editor tab carries no state: an empty object for parseState to validate.
export const environmentsTabStateSchema = /*#__PURE__*/ z.object({});
export type EnvironmentsTabState = z.infer<typeof environmentsTabStateSchema>;

// Every kind the merged tab store holds.
export type TabKind = SpaceTabKind | StudioTabKind;

export const TAB_KIND_MODE: Record<TabKind, TabScope> = {
  ...SPACE_TAB_KIND_MODE,
  ...STUDIO_TAB_KIND_MODE,
};

// Others want the derived `TabRecord` type below.
const tabRecordSchema = /*#__PURE__*/ z.discriminatedUnion('kind', [
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('repo-graph'),
    state: repoGraphTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('repo-file'),
    state: repoFileTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('local-file'),
    state: localFileTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('repo-diff'),
    state: repoDiffTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('repo-multi-diff'),
    state: repoMultiDiffTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('terminal'),
    state: terminalTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('script-run'),
    state: scriptRunTabStateSchema,
  }),
  /*#__PURE__*/ z.object({ ...tabRecordBase, kind: z.literal('data'), state: dataTabStateSchema }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('definition'),
    state: definitionTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('console'),
    state: consoleTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('document'),
    state: documentTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('keyvalue'),
    state: keyValueTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('stream'),
    state: streamTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('browse'),
    state: browseTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('http-request'),
    state: httpRequestTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('grpc-request'),
    state: grpcRequestTabStateSchema,
  }),
  /*#__PURE__*/ z.object({
    ...tabRecordBase,
    kind: z.literal('environments-editor'),
    state: environmentsTabStateSchema,
  }),
]);
export type TabRecord = z.infer<typeof tabRecordSchema>;
export type RepoGraphTabRecord = Extract<TabRecord, { kind: 'repo-graph' }>;
export type RepoFileTabRecord = Extract<TabRecord, { kind: 'repo-file' }>;
export type LocalFileTabRecord = Extract<TabRecord, { kind: 'local-file' }>;
export type RepoDiffTabRecord = Extract<TabRecord, { kind: 'repo-diff' }>;
export type RepoMultiDiffTabRecord = Extract<TabRecord, { kind: 'repo-multi-diff' }>;

export function asRepoGraphTab(tab: TabRecord | null | undefined): RepoGraphTabRecord | null {
  return tab && tab.kind === 'repo-graph' ? tab : null;
}

export function asRepoFileTab(tab: TabRecord | null | undefined): RepoFileTabRecord | null {
  return tab && tab.kind === 'repo-file' ? tab : null;
}

export function asRepoDiffTab(tab: TabRecord | null | undefined): RepoDiffTabRecord | null {
  return tab && tab.kind === 'repo-diff' ? tab : null;
}

export function defaultRepoGraphTabState(): RepoGraphTabState {
  return { viewState: null, reviewSession: null };
}

export function defaultRepoFileTabState(
  revealLine: number | null = null,
  rev: string | null = null,
): RepoFileTabState {
  return { revealLine, markdownReading: false, rev };
}

export function defaultLocalFileTabState(): LocalFileTabState {
  return { revealLine: null, markdownReading: false };
}

/**
 * No arguments: HEAD-vs-worktree. `openRepoCommitDiffTab` supplies the revision pair;
 * `openRepoReviewDiffTab` adds `review`.
 */
export function defaultRepoDiffTabState(
  revision?: {
    left: string;
    right: string;
    leftLabel: string;
    rightLabel: string;
  },
  review?: { branch: string; branchTip: string; leftLabel: string },
  working?: { branchId: string },
): RepoDiffTabState {
  return {
    left: revision?.left ?? null,
    right: revision?.right ?? null,
    leftLabel: revision?.leftLabel ?? null,
    rightLabel: revision?.rightLabel ?? null,
    review: review ?? null,
    working: working ?? null,
  };
}

/** `files` is captured at open time, the caller's job. */
export function defaultRepoMultiDiffTabState(
  files: string[],
  revision: { left: string; right: string; leftLabel: string; rightLabel: string },
  review?: ReviewRef,
): RepoMultiDiffTabState {
  return {
    left: revision.left,
    right: revision.right,
    leftLabel: revision.leftLabel,
    rightLabel: revision.rightLabel,
    files,
    review: review ?? null,
  };
}

export type DataTabRecord = Extract<TabRecord, { kind: 'data' }>;
export type DefinitionTabRecord = Extract<TabRecord, { kind: 'definition' }>;
export type ConsoleTabRecord = Extract<TabRecord, { kind: 'console' }>;
export type DocumentTabRecord = Extract<TabRecord, { kind: 'document' }>;
export type KeyValueTabRecord = Extract<TabRecord, { kind: 'keyvalue' }>;
export type StreamTabRecord = Extract<TabRecord, { kind: 'stream' }>;
export type BrowseTabRecord = Extract<TabRecord, { kind: 'browse' }>;
export type HttpRequestTabRecord = Extract<TabRecord, { kind: 'http-request' }>;
export type GrpcRequestTabRecord = Extract<TabRecord, { kind: 'grpc-request' }>;

export function asDataTab(tab: TabRecord | null | undefined): DataTabRecord | null {
  return tab && tab.kind === 'data' ? tab : null;
}

export function asConsoleTab(tab: TabRecord | null | undefined): ConsoleTabRecord | null {
  return tab && tab.kind === 'console' ? tab : null;
}

export function asDocumentTab(tab: TabRecord | null | undefined): DocumentTabRecord | null {
  return tab && tab.kind === 'document' ? tab : null;
}

export function asKeyValueTab(tab: TabRecord | null | undefined): KeyValueTabRecord | null {
  return tab && tab.kind === 'keyvalue' ? tab : null;
}

export function asStreamTab(tab: TabRecord | null | undefined): StreamTabRecord | null {
  return tab && tab.kind === 'stream' ? tab : null;
}

export function asBrowseTab(tab: TabRecord | null | undefined): BrowseTabRecord | null {
  return tab && tab.kind === 'browse' ? tab : null;
}

export function asHttpRequestTab(tab: TabRecord | null | undefined): HttpRequestTabRecord | null {
  return tab && tab.kind === 'http-request' ? tab : null;
}

export function asGrpcRequestTab(tab: TabRecord | null | undefined): GrpcRequestTabRecord | null {
  return tab && tab.kind === 'grpc-request' ? tab : null;
}

export function defaultDataTabState(pageSize: PageSize): DataTabState {
  return {
    pageSize,
    pageIndex: 0,
    filter: null,
    sort: null,
    projection: null,
    columnWidths: {},
    columnOrder: null,
    scrollTop: 0,
    scrollLeft: 0,
  };
}

export function defaultDefinitionTabState(): DefinitionTabState {
  return { pane: 'structure' };
}

export function defaultConsoleTabState(): ConsoleTabState {
  return { text: '', newResultSet: true };
}

export function defaultDocumentTabState(pageSize: PageSize = 100): DocumentTabState {
  return { expanded: {}, search: '', sort: null, projection: null, pageSize, pageIndex: 0 };
}

export function defaultKeyValueTabState(pageSize: PageSize = 100): KeyValueTabState {
  return { pageIndex: 0, pageSize };
}

export function defaultStreamTabState(pageSize: PageSize = 100): StreamTabState {
  return {
    pageSize,
    offsetFilter: null,
    partitions: [],
    timestampFilter: null,
    columnWidths: {},
    sqsVisibilityTimeoutSeconds: SQS_DEFAULT_VISIBILITY_TIMEOUT_SECONDS,
  };
}

export function defaultBrowseTabState(): BrowseTabState {
  return { levelPath: '', listWidth: 0 };
}
