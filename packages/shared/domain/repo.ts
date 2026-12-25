import { z } from 'zod';
import { paletteColorSchema } from './color';

// Mirrors bridge/coderepos.go's RepoSummary field-for-field.
export const repoSummarySchema = /*#__PURE__*/ z.object({
  id: z.string(),
  name: z.string().min(1).max(120),
  root: z.string(),
  repoId: z.string(),
  sortOrder: z.number(),
  color: paletteColorSchema,
  createdAt: z.string(),
  hidden: z.boolean(),
});
export type RepoSummary = z.infer<typeof repoSummarySchema>;

// A path absent from `status` is unchanged.
const fileStatusCodeSchema = /*#__PURE__*/ z.enum(['M', 'A', 'D', '?']);
export type FileStatusCode = z.infer<typeof fileStatusCodeSchema>;

const fileStatSchema = /*#__PURE__*/ z.object({ size: z.number(), hash: z.string() });
export type FileStat = z.infer<typeof fileStatSchema>;

const fileContentSchema = /*#__PURE__*/ z.object({
  kind: /*#__PURE__*/ z.enum(['found', 'binary', 'tooLarge', 'missing']),
  text: z.string(),
  bytes: z.number(),
  limitBytes: z.number(),
  language: z.string(),
  stat: fileStatSchema.optional(),
  // Found text that is not valid UTF-8: viewable, never editable.
  notUtf8: z.boolean().optional(),
  // A `.git` pointer file of a linked worktree, or a file under one: viewable, never editable.
  readOnly: z.boolean().optional(),
});
export type FileContent = z.infer<typeof fileContentSchema>;

export type FileRead = FileContent | { kind: 'unchanged'; stat?: FileStat };

// ReadFileForEdit: FileContent's classification plus the content hash a save must present;
// `notUtf8` for bytes JSON cannot carry, `readOnly` for a `.git` pointer file.
const editContentSchema = /*#__PURE__*/ z.object({
  kind: /*#__PURE__*/ z.enum(['found', 'binary', 'tooLarge', 'missing', 'notUtf8', 'readOnly']),
  text: z.string(),
  hash: z.string(),
  language: z.string(),
});
export type EditContent = z.infer<typeof editContentSchema>;

const writeFileResultSchema = /*#__PURE__*/ z.object({ hash: z.string() });
export type WriteFileResult = z.infer<typeof writeFileResultSchema>;

// One file an external open brought to a window: `repoId` and `relPath` in an imported repo, else
// `path`.
export interface OpenedFileTarget {
  path: string;
  repoId: string;
  relPath: string;
  line?: number;
  col?: number;
}

export interface OpenedFilesTerminalResolveArgs {
  terminalId: string;
  fallbackCwd: string;
  paths: string[];
}

export interface OpenedFilesTerminalOpenArgs {
  terminalId: string;
  fallbackCwd: string;
  path: string;
  line: number;
  col: number;
}

// Who opens an extension: Kira Space (`self`), another app (`other`), nobody (`none`), or unknown
// to the system (`unavailable`).
type FileHandlerState = 'self' | 'other' | 'none' | 'unavailable';

interface FileHandlerApp {
  path: string;
  bundleId: string;
  name: string;
}

export interface FileHandlerExt {
  ext: string;
  uti: string;
  state: FileHandlerState;
  handler: FileHandlerApp | null;
}

export interface FileHandlerGroup {
  id: string;
  extensions: FileHandlerExt[];
}

export interface FileHandlersStatus {
  supported: boolean;
  groups: FileHandlerGroup[];
}

export interface FileHandlersSetResult {
  unrestored: string[];
}

const diffSideSchema = /*#__PURE__*/ z.object({
  kind: /*#__PURE__*/ z.enum(['found', 'binary', 'tooLarge', 'missing']),
  text: z.string(),
  bytes: z.number(),
  limitBytes: z.number(),
  /** Worktree side only. */
  stat: fileStatSchema.optional(),
  /** HEAD side only: the blob id. */
  oid: z.string().optional(),
});
export type DiffSide = z.infer<typeof diffSideSchema>;

const diffContentSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  language: z.string(),
  head: diffSideSchema,
  worktree: diffSideSchema,
  contentHash: z.string().optional(),
});
export type DiffContent = z.infer<typeof diffContentSchema>;

export type DiffSideRead = DiffSide | { kind: 'unchanged'; stat?: FileStat; oid?: string };
export type DiffRead = Omit<DiffContent, 'head' | 'worktree'> & {
  head: DiffSideRead;
  worktree: DiffSideRead;
};

// A repository-wide search request, in Monaco's find-widget vocabulary.
const searchRequestSchema = /*#__PURE__*/ z.object({
  query: z.string(),
  regex: z.boolean(),
  caseSensitive: z.boolean(),
  wholeWord: z.boolean(),
});
export type SearchRequest = z.infer<typeof searchRequestSchema>;

const searchMatchSchema = /*#__PURE__*/ z.object({
  line: z.number(),
  column: z.number(),
  endColumn: z.number(),
  preview: z.string(),
  previewMatchStart: z.number(),
  previewMatchEnd: z.number(),
  truncatedStart: z.boolean(),
  truncatedEnd: z.boolean(),
});
const fileMatchesSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  matches: z.array(searchMatchSchema),
  truncated: z.boolean(),
});
export type FileMatches = z.infer<typeof fileMatchesSchema>;

const searchStatsSchema = /*#__PURE__*/ z.object({
  filesScanned: z.number(),
  filesMatched: z.number(),
  filesSkipped: z.number(),
  matches: z.number(),
  truncated: z.boolean(),
});
export type SearchStats = z.infer<typeof searchStatsSchema>;

const codeSearchEventSchema = /*#__PURE__*/ z.object({
  searchId: z.string(),
  seq: z.number(),
  files: z.array(fileMatchesSchema),
  done: z.boolean(),
  stats: searchStatsSchema.nullish(),
  error: /*#__PURE__*/ z.object({ code: z.string(), message: z.string() }).nullish(),
});
export type CodeSearchEvent = z.infer<typeof codeSearchEventSchema>;
