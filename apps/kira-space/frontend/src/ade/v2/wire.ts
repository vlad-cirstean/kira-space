// ADE v2 wire contract; mirrors apps/kira-space/internal/bridge/adewire. Changing a key, type or
// value set is a contract change.

import type { GitHostInfo, ReviewComment } from '@kira/git-ipc';

interface Jira {
  key: string;
  url: string;
}
/** The task's Jira slot as the backend sends it, with how the row reads. */
interface TaskJira extends Jira {
  face: LinkFace;
}
interface DirtyEntry {
  code: string;
  path: string;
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
interface Folder {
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

interface WorkflowError {
  line: number /* 0 = not line-specific */;
  message: string;
}
export interface WorkflowsResult {
  dir: string;
  /** Markdown playbooks in the same folder. */
  playbooks: PlaybookEntry[];
}
/** What Kira parses of a markdown playbook: its title and phase titles. */
interface Playbook {
  id: string;
  name: string;
  phases: string[];
}
interface PlaybookEntry {
  fileName: string;
  path: string;
  hash: string;
  playbook: Playbook | null /* null when the file cannot be read as text */;
  error: WorkflowError | null;
}

interface WorktreeSetup {
  state: 'running' | 'ready' | 'failed';
  startedAt: number;
  finishedAt: number | null;
  exitCode: number | null;
  /** Why it failed, '' otherwise. */
  note: string;
}
interface Deployment {
  env: string;
  deployedSha: string;
  checkedAt: number;
  status: 'deployed' | 'stale' | 'not deployed' | 'unknown' /* unknown: script failed, see error */;
  missingCommits: number;
  note: string;
  error: string;
}
interface Integration {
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
  /** The host's totals; absent when it does not say. */
  comments?: number;
  reviews?: number;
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
  /** Folder under Kira's worktree dir that holds the row's branch but is not the row's own. */
  unadoptedWorktree?: string;
  shared?: BranchPeer[];
  setup: WorktreeSetup | null /* null until a worktree exists */;
  /** The create or remove of the row's worktree in flight. */
  worktreeOp?: 'creating' | 'removing';
  /** Why the last create or remove of the row's worktree failed. */
  worktreeError?: string;
  integration: Integration[] /* one per configured target */;
  deployments: Deployment[];
  conflictsIfRebased: string[] /* paths conflicting if rebased onto latest base */;
  conflictCheck: 'checking' | 'done' | 'failed';
  conflictCheckReason: string /* '' unless failed */;
  dirty: DirtyEntry[];
  /** Fingerprint of `dirty`; '' when nothing is uncommitted. Discard sends the one it showed. */
  dirtyToken: string;
  lastCommitAt: number | null;
  /** Committed change since the base's merge base; absent while the base does not resolve. */
  diffStat?: { files: number; added: number; deleted: number };
  addedAt: number;
  /** '' user-made, 'agent' declared or named by an agent through the Kira Space tools. */
  origin: '' | 'agent';
  /** A scratch branch the board folds away unless it needs the owner. */
  temp?: boolean;
  /** The stored base no longer resolves (deleted or renamed). */
  baseMissing: boolean;
  /** Previous base's display name while a Change base awaits a verified rebase; '' otherwise. */
  basePendingFrom: string;
  /** The base was worked out from git when Kira adopted the row; any explicit set clears it. */
  baseInferred?: boolean;
  /** Tip of the branch's remote ref, upstream set or not; '' or absent when none. */
  remoteTip?: string;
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

type SandboxAccess = 'write' | 'read' | 'off';
interface RunSandboxBadge {
  access: SandboxAccess;
  /** False when the OS cannot enforce the profile: declared only. */
  enforced: boolean;
  denials: number;
  last: string;
}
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
export interface LaunchSandbox {
  access: 'off' | 'read' | 'write';
  /** Credential reads, SSH agent, keychain and git hooks off, on top of the access. */
  harden: boolean;
  /** on is open, off reaches the model API only, allowlist adds the hosts. */
  network: 'on' | 'off' | 'allowlist';
  /** "example.com" or "*.example.com"; read only with the allowlist network. */
  hosts: string[];
}
/** Whether this machine enforces a sandbox setting or only asks the agent to comply. */
export interface SandboxCoverage {
  access: 'enforced' | 'advisory';
  network: 'enforced' | 'advisory';
  harden: 'enforced' | 'advisory';
}
/** The sandbox refusal a task waits on, until the owner acknowledges it or changes the sandbox. */
export interface SandboxDenial {
  sessionId: string;
  op: string;
  target: string;
  at: number;
}
export interface Task {
  id: string;
  kind: 'task' | 'review' | 'parked';
  title: string /* '' = default title */;
  owner: string;
  jira: TaskJira | null;
  hostUrl: string;
  hostLink: HostLink | null /* hostUrl as a provider recognises it */;
  est: string /* '' none; extend-only */;
  /** Derived: the task's user notes, newest first, joined by a blank line. */
  notes: string;
  color: number;
  branchIds: string[];
  createdAt: number;
  /** The step the task is on, '' when none; status is the newest by the orchestrator or user. */
  step: string;
  status: string;
  /** The orchestrator finished the task, or the user marked it done. */
  done: boolean;
  handoverDrafts: Handover[];
  /** The orchestrator that spawned the task; may be archived, so not on the board. */
  parentId?: string;
  parentTitle?: string;
  parentArchived?: boolean;
  /** The Docker host the task runs in; absent is Local. */
  hostId?: string;
  /** The owner's sandbox for every agent session of the task. */
  sandbox: LaunchSandbox;
  /** The standing sandbox refusal; null when none. */
  sandboxDenial: SandboxDenial | null;
  /** Derived: whether an orchestrator can take a Kira request now. */
  orchestrator: OrchestratorInfo;
}
/** live idles, busy takes a request at its turn end, off has no running session. */
type OrchestratorState = 'live' | 'busy' | 'off';
interface OrchestratorInfo {
  state: OrchestratorState;
}
/** The text one stage leaves for the next; a draft has `state: 'draft'` and empty `toStepId`. */
interface Handover {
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
  /** The Kira session that wrote it; '' = user or unknown. */
  sessionId: string;
  createdAt: number;
  updatedAt: number;
}
/** How a link row reads; `hostKind` `repo` is a repo nickname, `jira` the tracker name. */
interface LinkFace {
  host: string;
  hostKind: 'web' | 'code' | 'repo' | 'jira' | '';
  primary: string;
  /** The primary text is an identifier (key, ref, branch, path): data font. */
  mono: boolean;
  secondary: string;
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
  | 'spawn'
  | 'restart'
  | 'stop.reminder'
  | 'auto.accept'
  | 'kind.change'
  | 'push'
  | 'sandbox.denied'
  | 'sandbox.set'
  | 'sandbox.ack'
  | 'session.start'
  | 'session.end'
  | 'session.finished'
  | 'session.input'
  | 'session.compact'
  | 'reminder.sent'
  | 'pr.open'
  | 'pr.merge'
  | 'pr.change'
  | 'ci.change';
type SessionEnded = 'closed' | 'exited' | 'crashed';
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
/** One append-only task record; offRoute and mailState are derived. */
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
  /** `ci.change`: passed | failed. `pr.change`: closed | approved | changesRequested. */
  status?: string;
  text?: string;
  deliveredAt?: number;
  /** A message's last paste, how far it got, and the other task it came from. */
  sentAt?: number;
  mailState?: 'queued' | 'held' | 'sent' | 'unconfirmed' | 'delivered';
  fromTitle?: string;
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
  /** Restart event: which restart this is. */
  attempt?: number;
  /** Review request: the comments it carried. */
  count?: number;
  /** Stop reminder: step or sync; compact on a session.compact that sent the compact text. */
  reminder?: StopReminderKind;
  /** Kira session events: the agent name ('' for the orchestrator), its last tool, a resumed
   * start, how it ended with its exit code. */
  agent?: string;
  tool?: string;
  resumed?: boolean;
  ended?: SessionEnded;
  code?: number;
  /** pr.open and pr.merge: the pull request number. */
  number?: number;
  /** Auto-accept: what was accepted, and for a task.create the sub-task made. */
  cause?: 'task.create';
  childId?: string;
  title?: string;
  /** sandbox.denied: the refused operation and its path or host. */
  op?: string;
  target?: string;
  /** sandbox.set: the choice the owner made. */
  sandbox?: LaunchSandbox;
}
type StopReminderKind = 'step' | 'sync' | 'compact';
type KiraRequestKind =
  | 'rebase'
  | 'queue'
  | 'changeBase'
  | 'review'
  | 'approve'
  | 'ciFailed'
  | 'changesRequested'
  | 'approved'
  | 'conflicts';
/** An agent the orchestrator started; model and effort are what it asked for. */
interface Spawned {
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
  status: string;
  /** The latest workflow.pick value; playbookFound says it names a playbook file. */
  playbook?: string;
  playbookFound?: boolean;
}
/** One branch's review comment threads; `sendBlocked` is why Send is refused, '' when it works. */
export interface ReviewBranchComments {
  branchId: string;
  repo: string;
  branch: string;
  gitRepoId: string;
  unsent: number;
  sendBlocked: string;
  comments: ReviewComment[];
}
export interface TaskReviewComments {
  branches: ReviewBranchComments[];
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
  branches: Branch[];
  plan: Plan;
  pairs: Pair[];
  repos: RepoState[] /* repos used by tasks only */;
  worktreeBasePath: string;
  autofetchMinutes: number;
  /** How this machine applies each sandbox setting. */
  sandboxCoverage: SandboxCoverage;
  /** Worktrees found in git that no task owns, with the tasks that may. */
  unattached?: UnattachedWorktree[];
}
interface UnattachedWorktree {
  codeRepoId: string;
  path: string;
  branch: string;
  candidates: string[];
  seenAt: number;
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
  name?: string /* spawned agent; absent for every other session */;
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
  resumes: string /* headless claude id */;
  cwd: string;
  sandbox: RunSandboxBadge | null /* tui manual step */;
  startedAt: number;
  lastActiveAt: number;
  background: number /* running tui: live background task count */;
  lastTool?: string /* last tool name the session ran */;
  /** Newest main Stop text at lastMessageAt ms. */
  lastMessage?: string;
  lastMessageAt?: number;
  unseen: boolean /* finished, not viewed since */;
}
export interface SessionsResult {
  sessions: Session[];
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
/** A base: a planner branch (branchId), a git ref (ref), or both empty for the repo main. */
export interface BaseChoice {
  ref: string;
  branchId: string;
}
export type Shelf = 'later' | 'backlog';
export interface ShelveTaskArgs {
  taskId: string;
  shelf: Shelf;
  beforeId: string /* '' = end of the shelf */;
}
export interface TaskArgs {
  taskId: string;
}
export interface ReadLogArgs {
  kind: LogKind;
  id: string;
  afterSeq: number;
}
