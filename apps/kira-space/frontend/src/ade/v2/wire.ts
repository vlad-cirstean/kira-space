// ADE v2 wire contract; mirrors apps/kira-space/internal/bridge/adewire. Changing a key, type or
// value set is a contract change.

import type {
  FileChange,
  FileDiffBody,
  GitHostInfo,
  LineRange,
  ReviewComment,
  ReviewCommentKind,
  ReviewFileStatus,
} from '@kira/git-ipc';
import type { FileStatusCode } from '@shared/domain/repo';
import type { RunOutcome } from '@shared/domain/runOutcome';
import type { StatusColour } from '@theme/colour';

/** One folder entry read from disk; a symlink is a file entry. */
export interface TaskFileEntry {
  name: string;
  dir: boolean;
}
/** One folder of a branch's worktree and its root; main when that root is the main worktree. */
export interface TaskFileDir {
  entries: TaskFileEntry[];
  truncated: boolean;
  root: string;
  main: boolean;
}
/** Worktree paths whose name holds the filter. */
export interface TaskFoundPaths {
  paths: { path: string; dir: boolean }[];
  truncated: boolean;
}
export type TaskFileStatus = Record<string, FileStatusCode>;
export interface TaskFilesDirArgs {
  branchId: string;
  dir: string;
}
export interface Jira {
  key: string;
  url: string;
}
/** The task's Jira slot as the backend sends it, with how the row reads. */
export interface TaskJira extends Jira {
  face: LinkFace;
}
interface DirtyEntry {
  code: string;
  path: string;
}
export interface RemoteOpError {
  kind: string;
  message: string;
  remoteMessage: string | null;
}

interface Environment {
  name: string;
  deployedShaScript: string;
}
export interface Repo {
  codeRepoId: string;
  name: string;
  nickname: string /* '' = use name */;
  path: string;
  source: string /* 'added' | folder path */;
  usedByTasks: boolean;
  integrationBranches: string[] /* besides main */;
  prepareScript: string;
  prepareTimeout: string;
  worktreeBasePath: string /* '' = the default */;
  environments: Environment[];
  file: string /* stem of the repo file that applies; '' = none */;
  problem: RepoProblem | null /* why that file is invalid; its last good values apply */;
}
interface RepoProblem {
  line: number;
  message: string;
}
export interface Folder {
  path: string;
  watch: boolean;
  hidden: boolean;
  repoCount: number;
  hiddenCount: number;
}
export interface ReposResult {
  repos: Repo[];
  folders: Folder[];
}
export interface FolderImportResult {
  folder: Folder;
  imported: string[] /* codeRepoIds */;
}

export type StepKind = 'agent' | 'script' | 'review' | 'manual';
/** A status id from the user's set. */
export type TaskStatus = string;
export type RunsOn = 'once' | 'each repo' | `only ${string}` /* nickname */;
/** A result a step reports through finish_step; `loop` routes back to the step or an earlier
 * one, counted against `maxReturns`. */
export interface StepResult {
  id: string;
  ok: boolean;
  description: string;
  next: string;
  loop: boolean;
}
/** One step of a workflow; fields of another `kind` hold their zero value. */
export interface WorkflowStep {
  id: string;
  name: string;
  kind: StepKind;
  status: TaskStatus;
  skip: boolean /* no task enters it by moving forward */;
  /** Manual: open a Claude Code session. */
  session: boolean;
  command: string;
  /** Agent, script, review; '' on a manual step and on an outside-repo step. */
  runsOn: RunsOn | '';
  /** Runs once in the task folder, outside every repo. */
  outsideRepo: boolean;
  before: 'auto' | 'approval' | '';
  results: StepResult[];
  /** Returns a result may make before the run stops; 0 = no limit (review steps only). */
  maxReturns: number;
  timeout: string;
  /** Agent prompt; manual: the session's first message. */
  prompt: string;
  allowedTools: string[] /* [] = none added */;
  /** The step's agent sessions get the DB MCP tools (not with a smart script). */
  dbMcp: boolean;
  /** Name of the smart script that replaces `prompt`; '' = a prompt step. */
  smartScript: string;
  /** Smart script values per param name. */
  params: Record<string, string[]>;
  review: ReviewStepConfig | null;
  /** What the agent or script may do; the kind's default when no block. */
  sandbox: StepSandbox;
  /** Agent provider id that runs the step's new conversations; '' = the Agent setting. */
  agent: string;
  /** Per provider id, setting key to value; `{}` = defaults. */
  settings: Record<string, Record<string, string>>;
  /** Referenced library step, absent when inline; other fields hold the effective values. */
  use?: string;
  promptExtra?: string;
}
/** One setting the editor offers, from the provider catalog. */
export interface StageSettingSpec {
  provider: string;
  providerLabel: string;
  key: string;
  kind: 'int';
  min: number;
  max: number;
  label: string;
  hint: string;
}
export type SandboxAccess = 'write' | 'read' | 'off';
/** A step's sandbox; `off` runs unwrapped. */
export interface StepSandbox {
  access: SandboxAccess;
  /** Extra read-only folders, absolute or `~/`. */
  read: string[];
  /** Extra read-write paths, absolute or `~/`. */
  allow: string[];
  network: boolean;
}
export interface ReviewStepConfig {
  sendTo: 'implementer' | 'new';
  /** Earlier prompt step whose session takes the comments; '' = the nearest one. */
  implementer: string;
}
export interface Workflow {
  id: string;
  name: string;
  steps: WorkflowStep[];
}
export interface WorkflowError {
  line: number /* 0 = not line-specific */;
  message: string;
}
export interface WorkflowEntry {
  fileName: string /* stable key */;
  path: string;
  workflow: Workflow | null /* last valid version; null if never valid */;
  error: WorkflowError | null /* current file's error */;
  usedBy: number;
  hash: string /* identifies the file text; Save sends it back as baseHash */;
}
export interface WorkflowsResult {
  dir: string;
  workflows: WorkflowEntry[];
  sandbox: SandboxSupport;
  stageSettings: StageSettingSpec[];
  steps: StepEntry[];
  stepsDir: string;
  /** Markdown playbooks in the same folder. */
  playbooks: PlaybookEntry[];
}
/** What Kira parses of a markdown playbook: its title and phase titles. */
interface Playbook {
  id: string;
  name: string;
  phases: string[];
}
export interface PlaybookEntry {
  fileName: string;
  path: string;
  hash: string;
  playbook: Playbook | null /* null when the file cannot be read as text */;
  error: WorkflowError | null;
}
export interface PlaybookText {
  fileName: string;
  path: string;
  text: string;
  hash: string /* identifies text; Save sends it back as baseHash */;
}
export interface StepEntry {
  fileName: string;
  path: string;
  step: WorkflowStep | null /* last valid version; null if never valid */;
  error: WorkflowError | null;
  /** Ids of workflows referencing the step. */
  usedBy: string[];
  hash: string;
}
export interface StepYaml {
  fileName: string;
  path: string;
  yaml: string;
  hash: string;
}
export interface StepValidation {
  step: WorkflowStep | null;
  error: WorkflowError | null;
} // exactly one non-null
export interface WorkflowYaml {
  fileName: string;
  path: string;
  yaml: string;
  hash: string /* identifies yaml; Save sends it back as baseHash */;
}
export interface WorkflowValidation {
  workflow: Workflow | null;
  error: WorkflowError | null;
} // exactly one non-null

export interface WorktreeSetup {
  state: 'running' | 'ready' | 'failed';
  startedAt: number;
  finishedAt: number | null;
  exitCode: number | null;
  /** Why it failed, '' otherwise. */
  note: string;
}
export interface Deployment {
  env: string;
  deployedSha: string;
  checkedAt: number;
  status: 'deployed' | 'stale' | 'not deployed' | 'unknown' /* unknown: script failed, see error */;
  missingCommits: number;
  note: string;
  error: string;
}
export interface Integration {
  target: string;
  status: 'merged' | 'stale' | 'not merged';
  note: string;
  recorded: boolean /* app's merge dialog recorded it */;
}
export interface ChangeRequest {
  number: number;
  title: string;
  state: string;
  url: string;
  /** The target branch; '' when unknown (an archived snapshot). */
  baseRef: string;
  /** '' | SUCCESS | FAILURE | PENDING | ERROR | EXPECTED. */
  checksState: string;
  /** '' | APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED. */
  reviewDecision?: string;
  /** '' | mergeable | conflicting. */
  mergeable?: string;
  autoMerge?: boolean;
}
/** Where a branch is checked out: a task, the main checkout, another worktree or nowhere. */
interface BranchHolder {
  kind: 'task' | 'main' | 'other' | 'none';
  taskId: string;
  branchId: string;
  worktree: string;
}
/** The row's own worktree is left on a detached commit; its branch is checked out elsewhere. */
interface BranchDetached {
  worktree: string;
  holder: BranchHolder;
  /** Local branch checked out in the folder now; '' = detached commit or nothing. */
  head: string;
}
interface BranchPeer {
  taskId: string;
  branchId: string;
  attached: boolean;
}
export interface Branch {
  id: string;
  taskId: string;
  codeRepoId: string;
  name: string /* '' until created */;
  kind: 'mine' | 'review' | 'parked';
  owner: string;
  base: string /* ref name */;
  baseBranchId: string /* '' if base is not a planner branch */;
  baseOwner: string /* '' if base is mine */;
  tip: string;
  ahead: number;
  behind: number;
  upstream: string;
  upstreamAhead: number;
  upstreamBehind: number;
  mergedIntoMain: boolean;
  mergedAt: number | null;
  worktree: string /* where the branch is checked out for this row; '' none or detached */;
  /** Set when the row's worktree is detached because its branch is checked out elsewhere. */
  detached?: BranchDetached;
  /** The branch and worktree were removed outside Kira Space. */
  branchMissing?: boolean;
  shared?: BranchPeer[];
  setup: WorktreeSetup | null /* null until a worktree exists */;
  integration: Integration[] /* one per configured target */;
  deployments: Deployment[];
  conflictsIfRebased: string[] /* paths conflicting if rebased onto latest base */;
  conflictCheck: 'checking' | 'done' | 'failed';
  conflictCheckReason: string /* '' unless failed */;
  dirty: DirtyEntry[];
  /** Fingerprint of `dirty`; '' when nothing is uncommitted. Discard sends the one it showed. */
  dirtyToken: string;
  lastCommitAt: number | null;
  addedAt: number;
  /** '' user-made, 'agent' declared or named by an agent through the Kira Space tools. */
  origin: '' | 'agent';
  /** The stored base no longer resolves (deleted or renamed). */
  baseMissing: boolean;
  /** Previous base's display name while a Change base awaits a verified rebase; '' otherwise. */
  basePendingFrom: string;
  /** A rebase, merge or cherry-pick is left half-done in the worktree. */
  rebaseInProgress: boolean;
}
export interface Pair {
  a: string;
  b: string /* branch ids */;
  shared: string[];
  conflicts: string[];
  /** True while the pair's merge-tree check runs; absent from an older backend. */
  checking?: boolean;
  /** True when the check failed all retries: conflicts are unknown, not none; Refresh retries. */
  checkFailed?: boolean;
}

export type RunState = 'pending' | 'running' | 'stuck' | 'failed' | 'back' | 'done' | 'review';
export interface Run {
  id: string;
  taskId: string;
  stepId: string;
  branchId: string /* once: first branch */;
  attempt: number;
  state: RunState;
  loops: number /* send-back round */;
  note: string;
  summary: string /* finish_step summary */;
  sessionId: string /* '' for script */;
  exitCode: number | null;
  startedAt: number | null;
  finishedAt: number | null;
  /** How the run ended; null while it runs and for older rows. */
  outcome: AdeRunOutcome | null;
  /** 'rebase' for a rebase run (outside the workflow), '' for a step run. */
  purpose: '' | 'rebase' | 'review';
  returns: number;
  /** A restart stopped the run mid-session; Resume continues its Claude conversation. */
  resumable: boolean;
  /** Where a review step run stands; null otherwise. */
  review: RunReview | null;
  /** The run's sandbox badge; null when it ran without one (script runs, older rows). */
  sandbox: RunSandboxBadge | null;
}
export interface RunSandboxBadge {
  access: SandboxAccess;
  /** False when the OS cannot enforce the profile: declared only. */
  enforced: boolean;
  denials: number;
  last: string;
}
interface SandboxSupport {
  enforced: boolean;
  /** The notice text when not enforced. */
  reason: string;
}
interface SandboxDenial {
  at: number;
  op: string;
  target: string;
  process: string;
}
export interface RunSandboxDetail {
  access: SandboxAccess;
  enforced: boolean;
  reason: string;
  write: string[];
  read: string[];
  allow: string[];
  network: boolean;
  /** The SBPL text as written; '' for access off. */
  profile: string;
  denials: SandboxDenial[];
  denialCount: number;
}
export type ReviewPhase = 'waiting' | 'sent' | 'working' | 'stuck' | 'done';
export interface RunReview {
  phase: ReviewPhase;
  round: number;
  route: 'implementer' | 'new';
  note: string;
}
/** An agent run that can take the review comments. */
interface ReviewCandidate {
  runId: string;
  step: string;
  attempt: number;
  finishedAt: number | null;
}
/** The latest send of a review run. */
interface ReviewRound {
  run: Run;
  n: number;
  route: 'implementer' | 'new';
  fallback: boolean;
  /** Commits the round added; null when unknown or not finished. */
  commits: number | null;
}
/** A branch's review step in its review window; `run` null = none. */
export interface ReviewStepState {
  run: Run | null;
  stepName: string;
  results: StepResult[];
  route: 'implementer' | 'new';
  targetRunId: string;
  defaultTargetRunId: string;
  candidates: ReviewCandidate[];
  round: ReviewRound | null;
}
export interface SendReviewArgs {
  runId: string;
  route: 'implementer' | 'new' | '';
  targetRunId: string;
}
export interface FinishReviewArgs {
  runId: string;
  result: string;
  note: string;
}
export interface ReviewEvent {
  taskId: string;
  branchId: string;
  /** A comment write names its review session here; taskId and branchId are then empty. */
  gitRepoId?: string;
  branch?: string;
}
/** What the agent reported beyond status and summary. */
interface AgentReport {
  conflictedFiles?: string[];
  lastGitError?: string;
  tried?: string;
}
interface BranchShas {
  branchId: string;
  name: string;
  before: string;
  after: string;
  onBase: boolean;
}
/** What git showed after a rebase run ended. */
interface RebaseFacts {
  verified: boolean;
  inProgress: boolean;
  aborted: boolean;
  ontoRef: string;
  ontoTip: string;
  conflictedFiles: string[];
  branches: BranchShas[];
  pushed: boolean | null;
}
/** `route`: where the result sent the step (`next`, `end`, `stop`, a step id, `back:<id>`,
 * `retry`). */
type AdeRunOutcome = RunOutcome & {
  report?: AgentReport;
  rebase?: RebaseFacts;
  route?: string;
};
/** A code host provider's display text. */
export type HostInfo = GitHostInfo;
export interface HostProviders {
  providers: HostInfo[];
}
export interface HostLink {
  provider: string;
  kind: 'changeRequest' | 'issue';
  ref: string;
}
export interface Task {
  id: string;
  kind: 'task' | 'review' | 'parked';
  title: string /* '' = default title */;
  owner: string;
  jira: TaskJira | null;
  hostUrl: string;
  hostLink: HostLink | null /* hostUrl as a provider recognises it */;
  workflowId: string /* '' = none */;
  entryStepId: string /* the step the task last entered | 'done' | '' without a workflow */;
  since: Record<
    string,
    number
  > /* '<stepId>/<branchId>' -> attempt; runs at or below it are history */;
  workflow: Workflow | null /* the version a started task runs; null until it starts */;
  workflowOutdated: boolean /* the live file differs from `workflow` */;
  est: string /* '' none; extend-only */;
  /** Derived: the task's user notes, newest first, joined by a blank line. */
  notes: string;
  color: number;
  branchIds: string[];
  runs: Run[];
  createdAt: number;
  statusId: TaskStatus;
  /** Who set the status last: a step change ('auto') or the user. */
  statusBy: 'auto' | 'user';
  /** The workflow step whose position set the status; '' before the task starts. */
  statusStep: string;
  handoverIn: Handover | null;
  handoverDrafts: Handover[];
  /** The orchestrator that spawned the task; may be archived, so not on the board. */
  parentId?: string;
  parentTitle?: string;
  parentArchived?: boolean;
  /** The Docker host the task runs in; absent is Local. */
  hostId?: string;
  /** Derived: the latest message to the user has no later orchestrator or user event. */
  needsYou?: boolean;
  /** Derived: whether an orchestrator can take a Kira request now. */
  orchestrator: OrchestratorInfo;
}
/** live idles, busy takes a request at its turn end, down ran once and is gone, none never ran. */
export type OrchestratorState = 'live' | 'busy' | 'down' | 'none';
export interface OrchestratorInfo {
  state: OrchestratorState;
  /** Kira requests the orchestrator has not received. */
  waiting: number;
}
/** The text one stage leaves for the next; a draft has `state: 'draft'` and empty `toStepId`. */
export interface Handover {
  id: string;
  taskId: string;
  fromStepId: string;
  fromStepName: string;
  toStepId: string /* 'done' = past the last step */;
  toStepName: string;
  body: string;
  /** 'orchestrator' = a child's brief, 'pass' = an orchestrator's pass handover, 'child' = a
   * child's finish copied into the parent. */
  source: 'agent' | 'run' | 'user' | 'orchestrator' | 'pass' | 'child';
  /** Set on 'orchestrator' and 'child' rows: the other task. */
  fromTaskId?: string;
  fromTaskTitle?: string;
  /** 'note' = a user note: source 'user', empty toStep*. */
  state: 'draft' | 'handed' | 'note';
  finished: boolean;
  dismissed: boolean;
  edited: boolean;
  /** A draft written for one branch of an each-repo step; '' otherwise. */
  targetBranchId?: string;
  /** `nick · branch` of that branch. */
  targetLabel?: string;
  /** The Kira session that wrote it; '' = user or unknown. */
  sessionId: string;
  createdAt: number;
  updatedAt: number;
}
/** Something a task produced or points at; detected rows have an empty `id`. */
export interface Artifact {
  id: string;
  kind: 'changeRequest' | 'issue' | 'branch' | 'deployment' | 'doc' | 'link';
  title: string;
  url: string;
  ref: string;
  status: string;
  repo: string;
  source: 'task' | 'host' | 'git' | 'agent' | 'user' | 'notes' | (string & {});
  /** The Kira session that reported it; '' = user, detected or unknown. */
  sessionId: string;
  createdAt: number;
  /** Where a found link appears, newest first. */
  foundIn?: ArtifactFound[];
  /** The Details section the link files under. */
  category: LinkCategory;
  /** Host line and primary text, computed by the backend. */
  face: LinkFace;
}
export type LinkCategory =
  | 'changeRequest'
  | 'issue'
  | 'branch'
  | 'deployment'
  | 'docs'
  | 'chat'
  | 'design'
  | 'other';
/** How a link row reads; `hostKind` `repo` is a repo nickname, `jira` the tracker name. */
export interface LinkFace {
  host: string;
  hostKind: 'web' | 'code' | 'repo' | 'jira' | '';
  primary: string;
  /** The primary text is an identifier (key, ref, branch, path): data font. */
  mono: boolean;
  secondary: string;
}
/** One note or handover that holds a found link. */
export interface ArtifactFound {
  handoverId: string;
  state: 'note' | 'draft' | 'handed' | (string & {});
  fromStep: string;
  toStep: string;
  /** The child task behind a mirrored note; '' otherwise. */
  fromTask: string;
  createdAt: number;
}
export interface ArtifactGap {
  source: string;
  repo: string;
}
export interface ArtifactsResult {
  artifacts: Artifact[];
  gaps: ArtifactGap[];
}
export interface AddLinkArgs {
  taskId: string;
  text: string;
}
export interface EditLinkArgs {
  taskId: string;
  slot: 'jira' | 'host' | 'stored';
  /** '' unless `slot` is 'stored'. */
  id: string;
  /** '' when `kind` is set. */
  text: string;
  kind: '' | Artifact['kind'];
}
/** Where a link landed: a task slot, a stored row, or `known` (already shown). */
export interface LinkResult {
  filed: 'jira' | 'host' | 'stored' | 'known';
  kind: Artifact['kind'];
  artifact: Artifact | null;
}
export interface RemoveArtifactArgs {
  taskId: string;
  id: string;
}
export interface DismissFoundLinkArgs {
  taskId: string;
  url: string;
}
/** One task-folder file whose content differs from what the app accepted. */
export interface DiskChange {
  path: string;
  kind: string;
  state: 'new' | 'edited' | 'missing';
  diff: string;
  /** Waiting for the user's approval. */
  pending: boolean;
  problem: string;
}
export interface DiskChangesArgs {
  taskId: string;
}
/** Empty `paths` resolves every change. */
export interface DiskResolveArgs {
  taskId: string;
  paths: string[];
}
export interface DetailsFolder {
  path: string;
}
export interface HandoversResult {
  handovers: Handover[];
}
type TimelineEventKind =
  | 'steps.set'
  | 'step.enter'
  | 'step.goto'
  | 'step.finish'
  | 'workflow.pick'
  | 'status.set'
  | 'message'
  | 'divergence'
  | 'spawn';
type StepDecision = 'accept' | 'sendBack' | 'skip' | 'divergence';
type TimelineActorRole = 'orchestrator' | 'step' | 'user' | 'kira';
type StepOutcome = 'done' | 'failed' | 'skipped';
export type StepMark = 'current' | 'done' | 'partial' | 'failed' | 'skipped' | 'added' | 'pending';
type StepEntryState = 'pending' | 'partial' | 'done' | 'skipped';
/** One entry of a step list, at the top or as a substep; steps are the entry's substeps. */
interface StepListEntry {
  name: string;
  goal?: string;
  onFail?: string;
  state?: StepEntryState;
  reason?: string;
  steps?: StepListEntry[];
}
export interface TimelineActor {
  role: TimelineActorRole;
  sessionId?: string;
  name?: string;
}
/** One append-only task record; offRoute is derived, deliveredAt is set on a received message. */
export interface TimelineEvent {
  id: string;
  taskId: string;
  at: number;
  kind: TimelineEventKind;
  actor: TimelineActor;
  steps?: StepListEntry[];
  step?: string;
  from?: string;
  to?: string;
  outcome?: StepOutcome;
  reason?: string;
  workflow?: string;
  status?: string;
  text?: string;
  deliveredAt?: number;
  offRoute?: boolean;
  /** The orchestrator's answer to a finished step. */
  decision?: StepDecision;
  /** The finish event id a decision or a forwarded message answers. */
  finishOf?: string;
  /** What a spawn event started. */
  spawn?: Spawned;
  /** Kira request message: its kind and the branch it concerns. */
  request?: KiraRequestKind;
  branchId?: string;
  branch?: string;
}
export type KiraRequestKind = 'rebase' | 'queue' | 'changeBase';
/** An agent the orchestrator started; model and effort are what it asked for. */
export interface Spawned {
  name: string;
  provider: string;
  model?: string;
  effort?: string;
  worktree: string;
}
/** A rail step or substep; closed counts the substeps that are done or skipped. */
export interface TimelineStep {
  name: string;
  goal?: string;
  onFail?: string;
  reason?: string;
  mark: StepMark;
  repeats: number;
  closed: number;
  steps?: TimelineStep[];
  /** The task picked a playbook and no phase of it bears this name. */
  offPlaybook?: boolean;
  /** The reason an accepted divergence gave. */
  divergence?: string;
}
export interface TaskTimeline {
  events: TimelineEvent[];
  steps: TimelineStep[];
  stepsText: string;
  /** Substeps closed and in all, over every step. */
  closed: number;
  total: number;
  current: string;
  statusId: string;
  needsYou: boolean;
  /** The latest workflow.pick value; playbookFound says it names a playbook file. */
  playbook?: string;
  playbookFound?: boolean;
}
/** One step of an attached proof session; data stays in the proof window's store. */
interface TaskProofStep {
  ordinal: number;
  id: string;
  description: string;
  view: 'table' | 'document' | 'keyvalue' | 'markdown' | 'image';
  source: string;
}
/** A task's proof: folder `proofs/<slug>/` and its cache; `sessionId` wrote it. */
export interface TaskProof {
  proofId: string;
  name: string;
  summary: string;
  closedAt: number;
  linkedAt: number;
  slug: string;
  sessionId: string;
  rev: number;
  pending: boolean;
  steps: TaskProofStep[];
}
export interface TaskProofsResult {
  proofs: TaskProof[];
}
/** A limit an exemption request asks to lift. */
interface DbAuditLimit {
  name: string;
  threshold: string;
}
/** An approval raised inside a DB MCP call. */
export interface DbAuditApproval {
  id: string;
  /** The approvals kind: db.query, db.response, db.exemption, kube.read, kube.response,
   * script.run, api.request or api.response. */
  subject: string;
  reason: string;
  stage: string;
  outcome:
    | 'pending'
    | 'approved'
    | 'denied'
    | 'timedOut'
    | 'abandoned'
    | 'queueFull'
    | 'tooLarge'
    | 'heldFull';
  raisedAt: number;
  resolvedAt: number | null;
  exemptionLimits: DbAuditLimit[];
  exemptionReason: string;
}
/** One tool call of an agent session on the DB MCP session server; the statement has no
 * literals. */
export interface DbAuditEntry {
  id: string;
  sessionId: string;
  stepId: string;
  stepName: string;
  tool: string;
  connectionName: string;
  mode: string;
  target: string;
  statement: string;
  statementLen: number;
  statementWithheld: boolean;
  statementTruncated: boolean;
  summary: string;
  status: 'running' | 'ok' | 'error' | 'refused' | 'cancelled';
  error: string;
  startedAt: number;
  durationMs: number | null;
  approvals: DbAuditApproval[];
}
export interface DbAuditArgs {
  taskId: string;
  /** 0 asks for the default page. */
  limit: number;
}
export interface DbAuditResult {
  entries: DbAuditEntry[];
  /** Every call the task holds; above entries.length means older calls remain. */
  total: number;
}
export interface DbAuditEvent {
  taskId: string;
}
export interface AddNoteArgs {
  taskId: string;
  body: string;
}
export interface UpdateHandoverArgs {
  id: string;
  /** '' deletes the row. A note row may reach 1 MiB, other rows 16 KiB. */
  body: string;
  /** The row's `updatedAt` when the edit began; a newer row refuses the write. 0 skips it. */
  updatedAt: number;
}
/** `notes` replaces the stage's draft handover; '' drops it; absent keeps it. */
export interface StepDoneArgs {
  taskId: string;
  notes?: string | null;
  /** Closes the move's stage sessions first. */
  closeSessions?: boolean;
}
/** The 9 task status colours. */
export type StatusColor = StatusColour;
/** One status of the user's set; Kira reads no meaning into its name, colour or order. */
export interface TaskStatusDef {
  id: TaskStatus;
  name: string;
  color: StatusColor;
}
/** Status per automatic change, '' keeps the current; `new` is required (new tasks, and tasks
 * back at the first step). */
export interface StatusDefaults {
  new: TaskStatus;
  step: TaskStatus | '';
  review: TaskStatus | '';
  finished: TaskStatus | '';
}
export interface Plan {
  day: Record<string, string> /* taskId -> ISO date; absent = Later */;
  order: string[] /* taskIds */;
  queuedAfter: Record<string, string> /* branchId -> branchId */;
  unpushed: Record<string, boolean>;
  backlog: string[] /* Backlog shelf taskIds in order */;
  /** Version of `order`; a plan write names the one it started from. */
  orderRev: string;
}
export interface HistoryEntry {
  taskId: string;
  /** The orchestrator that spawned the task; '' for none. */
  parentId?: string;
  title: string;
  /** The task's issue key; '' for none. */
  jiraKey?: string;
  codeRepoIds: string[];
  mergedAt: number | null;
  archivedAt: number;
}
export interface RepoState {
  codeRepoId: string;
  mainName: string /* '' unresolved */;
  remote: string;
  lastFetchAt: number | null;
  /** Repo facts shown from the last good, past the deadline; a push follows. */
  updating?: boolean;
}
/** Archived tasks, newest first; read apart from the board. */
export interface HistoryResult {
  history: HistoryEntry[];
}
export interface Board {
  tasks: Task[];
  statuses: TaskStatusDef[];
  statusDefaults: StatusDefaults;
  branches: Branch[];
  plan: Plan;
  pairs: Pair[];
  repos: RepoState[] /* repos used by tasks only */;
  worktreeBasePath: string;
  autofetchMinutes: number;
}
interface RepoHost {
  codeRepoId: string;
  kind: 'ok' | 'disabled' | 'unavailable';
  host: HostInfo | null;
}
export interface ArchivedTask {
  task: Task;
  archivedAt: number;
  branches: ArchivedBranch[];
}
interface ArchivedBranch {
  id: string;
  codeRepoId: string;
  name: string /* '' = never created */;
  addedAt: number;
  /** Detached from the task before the archive. */
  removed: boolean;
}
export interface ChangeRequestsResult {
  repos: RepoHost[];
  branches: Record<string, ChangeRequest> /* branchId */;
  branchUrls: Record<string, string> /* branchId -> web page; absent without a host */;
}

export interface CandidateBranch {
  codeRepoId: string;
  name: string;
  author: string;
  lastCommitAt: number;
  remoteOnly: boolean;
  mine: boolean;
  /** Tracked remote branch (`origin/feat-x`), '' for none. */
  upstream: string;
  /** Checked out in the repo's main worktree. */
  current: boolean;
  /** Tip commit's first line. */
  subject: string;
  /** Checked out in some worktree. */
  worktree: boolean;
}
export interface CandidateBranchesArgs {
  /** '' = every repo. */
  codeRepoId: string;
}
export interface CandidateBranchesResult {
  branches: CandidateBranch[] /* newest first */;
}
export interface AddExistingBranchResult {
  task: Task;
  branch: Branch;
}
interface MergedInto {
  branchId: string;
  target: string;
}
interface RepoRefresh {
  codeRepoId: string;
  refsChanged: number;
  mergedInto: MergedInto[];
  error: RemoteOpError | null;
}
export interface RefreshResult {
  repos: RepoRefresh[];
}
export interface ForcePushResult {
  branchId: string;
  error: RemoteOpError | null;
}
export interface BranchRisk {
  branchId: string;
  worktree: string;
  dirty: DirtyEntry[];
  unmerged: number;
  blocked: string;
  /** Fingerprint of `dirty`; '' when nothing is uncommitted. */
  dirtyToken: string;
}
export interface ArchiveRisk {
  taskId: string;
  branches: BranchRisk[];
}

export type RequiredServiceState = 'running' | 'stopped' | 'noWorktree' | 'invalid';
export interface RequiredService {
  codeRepoId: string;
  /** Empty for a service that runs in its own folder. */
  branchId: string;
  script: string;
  /** Empty when the state is invalid. */
  scriptId: string;
  params: Record<string, string[]>;
  state: RequiredServiceState;
  runId: string;
  problem: string;
}
export interface RequiredServices {
  items: RequiredService[];
}

export interface StartRunResult {
  runIds: string[];
}
export type LogKind = 'run' | 'setup';
export interface LogChunk {
  seq: number;
  at: number;
  stream: 'stdout' | 'stderr' | 'event';
  text: string;
}
export interface LogPage {
  kind: LogKind;
  id: string;
  chunks: LogChunk[];
  nextSeq: number;
  done: boolean;
  truncated: boolean;
}
export interface Session {
  id: string;
  agentSessionId: string;
  provider: string;
  mode: 'tui' | 'headless';
  state: 'running' | 'stopped';
  activity:
    | ''
    | 'input'
    | 'working'
    | 'waiting'
    | 'idle' /* headless; TUI comes from agent events */;
  terminalId: string /* tui */;
  taskId: string;
  branchId: string /* '' = task-level */;
  stepId: string;
  runId: string /* headless */;
  resumes: string /* headless claude id */;
  purpose: '' | 'review';
  cwd: string;
  sandbox: RunSandboxBadge | null /* tui manual step */;
  startedAt: number;
  lastActiveAt: number;
  background: number /* running tui: live background task count */;
  unseen: boolean /* finished, not viewed since */;
}
export interface SessionsResult {
  sessions: Session[];
}
export interface Launch {
  terminalId: string;
  sessionId: string;
  command: string;
  cwd: string;
}

export interface WindowKeyArgs {
  windowKey: string;
}
export interface TaskFilesWindowTarget {
  taskId: string;
}
export interface ReviewWindowTarget {
  taskId: string;
  branchId: string;
  codeRepoId: string;
  gitRepoId: string;
  branch: string;
  base: string;
  worktree: string;
  changeRequest: number /* the task link's change request; 0 = find it by branch */;
}
export interface ReviewWorking {
  worktree: string /* '' = the branch has no worktree */;
  head: string;
  files: FileChange[];
  reviews: Record<string, ReviewFileStatus> /* uncommitted review status by path */;
  promoted: string[] /* paths whose uncommitted review moved onto a commit in this call */;
  contentHashes: Record<string, string> /* worktree content hash by path; echo it on a list mark */;
}
export interface ReviewWorkingDiffArgs {
  branchId: string;
  path: string;
}
export interface ReviewWorkingFileReview {
  path: string;
  body: FileDiffBody;
  reviewedRanges: LineRange[] /* worktree line numbers */;
  lineCount: number;
  contentKind: string /* 'text' | 'binary' | 'tooLarge' | 'absent' */;
}
export interface ReviewWorkingMarkArgs {
  branchId: string;
  paths: string[];
  reviewed: boolean;
  ranges: LineRange[] | null /* one path only; null = the whole file */;
  contentHashes?: Record<
    string,
    string
  > /* hash the user saw by path; E_CONFLICT, nothing marked, when any changed */;
}
export interface ReviewWorkingStampArgs {
  branchId: string;
  paths: string[];
}
export interface ReviewWorkingStamp {
  stamp: string /* digest of size, mtime and mode of the listed worktree files; '' without a worktree */;
}
/** One ref of a review against its remote twin; counts are local refs as of the last fetch. */
export interface RefSync {
  name: string /* spelling the review uses: feat/x or origin/feat/x */;
  short: string /* branch name without remote */;
  local: boolean;
  twin: string /* '' when none */;
  ahead: number;
  behind: number;
  state: 'current' | 'behind' | 'ahead' | 'diverged' | 'remote' | 'noRemote';
  worktree: string /* where name is checked out; '' when nowhere */;
}
export interface ReviewSync {
  remote: string /* default remote; '' when none */;
  lastFetchAt: number | null;
  branch: RefSync;
  base: RefSync;
}
export interface ReviewUpdateLocalArgs {
  branchId: string;
  side: 'branch' | 'base';
}
export interface ReviewFetchResult {
  error: RemoteOpError | null;
}
export interface ReviewWorkingMarkResult {
  files: { path: string; review: ReviewFileStatus }[];
}
export interface ReviewWorkingCommentsResult {
  comments: ReviewComment[];
}
export interface ReviewWorkingCommentAddArgs {
  branchId: string;
  path: string;
  range: LineRange;
  body: string;
  kind: ReviewCommentKind;
  contentHash?: string /* E_CONFLICT when the file changed since */;
}
export interface ReviewAgentState {
  session: Session | null;
  hostWindowKey: string /* '' = not running */;
}
export interface ReviewAgentLaunch {
  launch: Launch;
  resumed: boolean;
  note: string /* '' or why a fresh one started */;
}
export interface ReviewForwardText {
  text: string;
}
export interface ForwardReviewResult {
  count: number;
}
interface PanelForwardItem {
  key: string;
  kind: 'note' | 'handover' | 'link' | 'field';
  label: string;
  at: number;
}
interface ForwardTarget {
  sessionId: string;
  badge: string;
}
export interface PanelForward {
  stepId: string;
  stepName: string;
  items: PanelForwardItem[];
  targets: ForwardTarget[];
  unreachable: number /* running sessions that take no message */;
  dropped: number;
  preview: string;
}
interface PanelForwardFailure {
  sessionId: string;
  error: string;
}
export interface PanelForwardResult {
  sent: string[];
  ended: string[];
  failed: PanelForwardFailure[];
}

export interface RunsChangedEvent {
  runs: Run[];
}
/** What a board push changed; absent on an older backend reads as everything
 * (`normalizeBoardEvent`). */
export interface BoardChangedEvent {
  /** False: no ref, branch fact or change request changed. */
  refs?: boolean;
  /** Tasks the push touches; null or absent means all. */
  taskIds?: string[] | null;
  /** True: archived tasks may have changed; refetch the history. */
  history?: boolean;
}
export interface LogEvent {
  kind: LogKind;
  id: string;
  chunks: LogChunk[];
}
export interface OpenSessionEvent {
  taskId: string;
  branchId: string;
  sessionId: string;
}

/** A phone started this launch; the window opens its terminal and answers with
 * `mobileLaunchOpened`. */
export interface WindowOpenLaunchEvent {
  launch: Launch;
  taskId: string;
  branchId: string;
  /** Kira started the agent: open its terminal and keep the selection. */
  background?: boolean;
}

export interface CreateTaskArgs {
  title: string;
  jira: Jira | null;
  /** A pasted issue or PR link or Jira key; the backend reads it and refuses anything else. */
  linkText?: string;
  hostUrl: string;
  /** The first note; '' adds none. */
  notes: string;
  codeRepoIds: string[];
  workflowId: string;
  bases: Record<string, BaseChoice>;
  /** Plan day (YYYY-MM-DD) the task lands on; null lands in Later. */
  day: string | null;
  /** Runs the task in this Docker host; absent is Local. Fixed for the task's life. */
  hostId?: string;
}
/** A base: a planner branch (branchId), a git ref (ref), or both empty for the repo main. */
export interface BaseChoice {
  ref: string;
  branchId: string;
}
export interface SetBranchBaseArgs {
  branchId: string;
  base: BaseChoice;
}
export interface OntoArgs {
  branchId: string;
  /** null = the current base. */
  onto: BaseChoice | null;
  /** A review branch id: rebase onto it and queue after it. */
  queueWith: string;
  push: boolean;
  autostash: boolean;
}
export interface RebaseArgs extends OntoArgs {
  /** '' = the default prompt. */
  message: string;
}
interface RebaseStackItem {
  branchId: string;
  name: string;
  worktree: string;
  ontoRef: string;
}
type RebaseBlockerKind =
  | 'dirty'
  | 'running'
  | 'inProgress'
  | 'baseMissing'
  | 'parentDraft'
  | 'noWorktree'
  | 'attachedElsewhere'
  | 'setup';
export interface RebaseBlocker {
  branchId: string;
  kind: RebaseBlockerKind;
  text: string;
}
export interface RebasePreview {
  prompt: string;
  suffix: string;
  stack: RebaseStackItem[];
  blockers: RebaseBlocker[];
  noOp: boolean;
}
export interface AskArgs {
  branchId: string;
  request: KiraRequestKind;
  onto: BaseChoice | null;
  queueWith: string;
  push: boolean;
  autostash: boolean;
  message: string;
}
/** delivered: the orchestrator took the request now; noOp: nothing needed doing. */
export interface AskResult {
  delivered: boolean;
  noOp: boolean;
}
export interface RebaseStart {
  runId: string;
  noOp: boolean;
}
export interface RepoBranchesArgs {
  codeRepoId: string;
  branchId: string;
}
export type BaseExclusion = '' | 'self' | 'stacked';
interface BasePick {
  name: string;
  local: boolean;
  remote: boolean;
  branchId: string;
  taskId: string;
  taskTitle: string;
  draft: boolean;
  /** Why it cannot be chosen; '' = choosable. */
  excluded: BaseExclusion;
}
export interface RepoBranches {
  mainName: string;
  previous: string;
  branches: BasePick[];
}
export interface TaskPatch {
  title: string | null;
  jira: Jira | null;
  clearJira: boolean;
  hostUrl: string | null;
  est: string | null;
  color: number | null;
  kind: 'task' | 'parked' | null;
  statusId: TaskStatus | null;
}
/** `id` '' = a new status; `reassign` moves each removed id's tasks, and `defaults` naming it,
 * to the mapped id. */
export interface SaveStatusesArgs {
  statuses: TaskStatusDef[];
  defaults: StatusDefaults;
  reassign: Record<string, string>;
}
export interface SaveStatusesResult {
  statuses: TaskStatusDef[];
  defaults: StatusDefaults;
}
export interface UpdateTaskArgs {
  taskId: string;
  patch: TaskPatch;
} // null field = unchanged
export interface AddTaskRepoArgs {
  taskId: string;
  codeRepoId: string;
  base: BaseChoice | null;
}
export interface SetTaskBranchArgs {
  branchId: string;
  name: string;
  /** true = attach the git branch `name`; false = create a branch of that name. */
  existing: boolean;
  /** The `Branch.dirtyToken` the user saw; deletes exactly that set. '' discards nothing. */
  discardToken: string;
}
export interface RemoveTaskRowArgs {
  branchId: string;
  /** The `Branch.dirtyToken` the user saw; deletes exactly that set. '' discards nothing. */
  discardToken: string;
}
export interface ArchiveTaskArgs {
  taskId: string;
  /** Branch id to the confirmed `BranchRisk.dirtyToken`; a dirty worktree without a matching
   * token refuses the archive. */
  discardTokens: Record<string, string>;
}
export interface UpdateTaskRepoArgs {
  branchId: string;
  codeRepoId: string;
}
export interface AddExistingBranchArgs {
  codeRepoId: string;
  name: string;
  taskId: string /* '' = new task */;
}
export interface HostLinkArgs {
  url: string;
  taskId: string /* '' = new task; ResolveHostLink ignores it */;
}
export interface LinkTextArgs {
  text: string;
}
/** What pasted text is: "changeRequest", "issue", "jira", "branch" (a tree link) or "". */
export interface LinkReading {
  kind: '' | 'changeRequest' | 'issue' | 'jira' | 'branch';
  label: string;
}
export interface HostLinkTarget {
  codeRepoId: string;
  remote: string;
  branch: string /* local name AddHostLink attaches */;
  headOwner: string /* '' unless fork */;
  fork: boolean;
  author: string /* change request author login; '' for a branch link */;
  changeRequest: ChangeRequest | null;
  onTaskId: string /* live task already holding branch */;
}
export interface SetPlanArgs {
  /** `plan.orderRev` the order was built from; a changed order refuses the write. */
  orderRev: string;
  order: string[];
  days: Record<string, string | null> /* null = Later */;
}
export interface SetQueuedAfterArgs {
  branchId: string;
  afterBranchId: string /* '' = clear */;
}
export interface RefreshArgs {
  codeRepoIds: string[] /* [] = every repo used by tasks */;
}
export interface BranchArgs {
  branchId: string;
}

export interface TaskFilesLaunchers {
  reveal: 'finder' | 'explorer' | 'fileManager' | 'none';
  editor: boolean;
}
export type Shelf = 'later' | 'backlog';
export interface ShelveTaskArgs {
  taskId: string;
  shelf: Shelf;
  beforeId: string /* '' = end of the shelf */;
}
export interface CaptureTaskArgs {
  title: string;
  /** A tracker link or Jira key the task is created linked to. */
  link?: string;
  day: string | null;
}
export interface FileNameArgs {
  fileName: string;
}
export interface SaveWorkflowArgs {
  fileName: string;
  workflow: Workflow;
  baseHash: string /* the entry hash the draft was built on; '' skips the check */;
}
export interface SaveWorkflowYamlArgs {
  fileName: string;
  yaml: string;
  baseHash: string /* the yaml hash the text was edited from; '' skips the check */;
}
export interface ValidateWorkflowYamlArgs {
  yaml: string;
}
export interface SavePlaybookArgs {
  fileName: string;
  text: string;
  baseHash: string /* the text hash it was edited from; '' skips the check */;
}
/** A .md playbook, or a workflow .yaml file, which is converted. */
export interface ImportPlaybookArgs {
  path: string;
}
export interface NewPlaybookArgs {
  name: string;
}
export interface SaveStepArgs {
  fileName: string;
  step: WorkflowStep;
  baseHash: string;
}
export interface SaveStepYamlArgs {
  fileName: string;
  yaml: string;
  baseHash: string;
}
export interface ValidateStepYamlArgs {
  yaml: string;
}
export interface NewStepArgs {
  name: string;
  kind: StepKind;
  from: WorkflowStep | null;
}
export interface DeleteStepArgs {
  fileName: string;
}
export interface FolderArgs {
  path: string;
  watch: boolean;
}
export interface FolderHiddenArgs {
  path: string;
  hidden: boolean;
}
export interface PathArgs {
  path: string;
}
export interface RecordMergeArgs {
  branchId: string;
  target: string;
}
export interface BeginMergeArgs {
  branchId: string;
  target: string;
  push: boolean;
}

export interface StartRunArgs {
  taskId: string;
  branchNames: Record<string, string> /* branchId -> name, '' = derived from the task title */;
  message: string;
  fromStepId?: string;
}
export interface StepArgs {
  taskId: string;
  stepId: string;
}
export interface RunArgs {
  runId: string;
}
export interface MarkSessionSeenArgs {
  sessionId: string;
}
export interface SessionSandboxArgs {
  sessionId: string;
}
export interface TaskArgs {
  taskId: string;
}
export interface ReadLogArgs {
  kind: LogKind;
  id: string;
  afterSeq: number;
}
export interface TakeOverArgs {
  sessionId: string;
  stopIfRunning: boolean /* false on a running run = E_BAD_REQUEST */;
}
export interface RestartSessionArgs {
  sessionId: string;
}
export interface CloseSessionArgs {
  sessionId: string;
}
export interface LaunchStepArgs {
  taskId: string;
  message: string;
  fromStepId?: string;
}
export interface StartAdHocArgs {
  branchId: string;
  /** Provider id; '' = the Agent setting. */
  provider: string;
}
export interface StartBranchArgs {
  branchId: string;
  message: string;
}
export interface SetTaskWorkflowArgs {
  taskId: string;
  workflowId: string;
  /* Accepts deleting runs and logs up to the refusal's counts; E_CONFLICT again if more. */
  confirmed?: boolean;
  confirmedRuns?: number;
  confirmedLogs?: number;
}
export interface SetTaskStepArgs {
  taskId: string;
  stepId: string;
  fromStepId?: string;
  notes?: string | null;
  /** Closes the stage sessions of the move first. */
  closeSessions?: boolean;
}
/** Starts the next pass of a finished orchestrator: back to the first step, `notes` as the
 * user's message. */
export interface NextPassArgs {
  taskId: string;
  fromStepId?: string;
  notes?: string | null;
  closeSessions?: boolean;
}
export interface NextPassResult {
  stepId: string;
  started: boolean;
}
export interface SendArgs {
  sessionId: string;
  message: string;
}
export interface FocusSessionArgs {
  sessionId: string;
  taskId: string;
}

/** A tracked item with changes the user has not seen; concepts are unfiltered, the renderer
 * applies tracking settings. */
export interface TrackedUpdate {
  taskId: string;
  /** `cr:<branchId>` or `branch:<branchId>`. */
  itemKey: string;
  kind: 'changeRequest' | 'branch';
  branchId: string;
  label: string;
  concepts: string[];
  /** Count per concept. */
  counts: Record<string, number>;
  changedAt: number;
  /** When the snapshot shown was taken; send it back with MarkTrackedSeen. */
  observedAt: number;
}
export interface TrackedUpdatesResult {
  updates: TrackedUpdate[];
}
export interface MarkTrackedSeenArgs {
  taskId: string;
  /** Empty = every item of the task. */
  itemKeys: string[];
  /** The newest `observedAt` the user was shown; later changes stay unseen. */
  observedAt: number;
}
