import { t } from '@theme/i18n';
import { runStateLabel } from '../runState';
import type {
  Branch,
  RunReview,
  RunSandboxBadge,
  RunState,
  RunsOn,
  StepKind,
  StepResult,
  Task,
  TaskStatus,
  Workflow,
  WorkflowStep,
} from '../wire';
import { defaultResults } from './stepResults';

// Runs are the backend's: a stuck run arrives as `state: 'stuck'`.

/** `skipped`: a route went past the step, or the step is marked skip; it never runs. */
export type StepState = 'pending' | 'running' | 'review' | 'stuck' | 'failed' | 'done' | 'skipped';

export interface StepRun {
  branchId: string;
  state: RunState;
  loops: number;
  /** Times the step went back, up to and including this run. */
  returns: number;
  note: string;
  /** The stored outcome's reason, '' while none. */
  reason: string;
  /** The step result the agent reported, '' while none. */
  result: string;
  /** Whether that result was ok; null while none. */
  ok: boolean | null;
  /** Where the result sent the step: next, end, stop, a step id, `back:<id>` or `retry`. */
  route: string;
  runId: string;
  sessionId: string;
  finishedAt: number | null;
  resumable: boolean;
  /** Review step run: where it stands; null on every other run. */
  review: RunReview | null;
  /** Sandbox badge; null when the run had none. */
  sandbox: RunSandboxBadge | null;
}

export interface StepProgress {
  id: string;
  /** 1-based position in the workflow. */
  n: number;
  name: string;
  kind: StepKind;
  skip: boolean;
  /** Task status while the task is at this step. */
  status: TaskStatus;
  session: boolean;
  /** Script step: the shell command; '' on other kinds. */
  command: string;
  runsOn: RunsOn;
  /** The step works in the task folder, never on a repo. */
  outsideRepo: boolean;
  /** The step cannot start until the task has a repo. */
  needsRepo: boolean;
  before: 'auto' | 'approval';
  /** The step's results with their routes; empty on a manual step. */
  results: StepResult[];
  /** Returns the step may make before the run stops; 0 = no limit. */
  maxReturns: number;
  /** Name of the smart script the step runs, else ''. */
  smartScript: string;
  state: StepState;
  /** One entry per target branch, in task branch order; a branch without a run is `pending`. */
  runs: StepRun[];
  /** Pending, gated on approval, and the previous step is done. */
  approval: boolean;
  /** 0..1: share of target runs done. */
  frac: number;
}

interface StepSegment {
  id: string;
  name: string;
  kind: StepKind;
  state: 'done' | 'current' | 'blocked' | 'todo' | 'skipped';
}

type ProgressTone = 'green' | 'red' | 'amber';

export interface TaskProgress {
  hasWorkflow: boolean;
  finished: boolean;
  /** The step the task is at; null when finished or the workflow is unavailable. */
  step: StepProgress | null;
  /** Index of the current step, -1 when finished or the workflow is unavailable. */
  stepIndex: number;
  /** Index of the step the task last entered; earlier steps are history. */
  entryIndex: number;
  steps: StepProgress[];
  /** Automatic steps done or skipped. */
  doneSteps: number;
  /** Automatic steps of the workflow, skipped ones not counted. */
  totalSteps: number;
  bad: boolean;
  segments: StepSegment[];
  /** `Spec`, `Implement 2/5`, `Done`. */
  label: string;
  /** Precise bar while the current step is automatic. */
  showBar: boolean;
  percent: number;
  tone: ProgressTone;
  /** One row per workflow step for the progress tooltip. */
  tipRows: ProgressTipRow[];
}

export interface ProgressTipRow {
  id: string;
  label: string;
  value: string;
  /** The step the task is at. */
  current: boolean;
}

export interface ProgressInput {
  task: Task;
  /** The task's workflow; `null` when deleted or never valid. */
  workflow: Workflow | null;
  branch: (id: string) => Branch | undefined;
  /** Repo nickname, falling back to its name. */
  repoNick: (codeRepoId: string) => string;
}

/** Target of an outside-repo step, or of a step on an orchestrator task with no branch: a
 * branchless run in the task folder. */
const TASK_TARGET = '';

/** Branches a step runs on: `once` the first mine branch, `each repo` every mine branch, `only
 * <nick>` that repo's. Mirrors Go `stepTargets`. */
function stepTargets(
  i: ProgressInput,
  runsOn: RunsOn | '',
  kind: StepKind,
  outsideRepo: boolean,
  pinned: boolean,
): string[] {
  if (pinned || outsideRepo) return [TASK_TARGET];
  const mine = i.task.branchIds.filter((id) => i.branch(id)?.kind === 'mine');
  if (!mine.length) {
    return i.task.kind === 'orchestrator' && kind !== 'review' && !runsOn.startsWith('only ')
      ? [TASK_TARGET]
      : [];
  }
  if (runsOn === 'once') return mine.slice(0, 1);
  if (runsOn.startsWith('only ')) {
    const nick = runsOn.slice(5);
    return mine.filter((id) => i.repoNick(i.branch(id)?.codeRepoId ?? '') === nick);
  }
  return mine;
}

function aggregate(states: readonly RunState[]): StepState {
  if (!states.length) return 'pending';
  if (states.includes('stuck')) return 'stuck';
  if (states.includes('failed')) return 'failed';
  if (states.includes('review')) return 'review';
  if (states.includes('running') || states.includes('back')) return 'running';
  return states.every((s) => s === 'done') ? 'done' : 'pending';
}

function runFraction(r: StepRun): number {
  return r.state === 'done' ? 1 : 0;
}

/** The step defaults for display: kind-fixed fields filled in. */
function stepDef(
  s: WorkflowStep,
): Omit<StepProgress, 'n' | 'state' | 'runs' | 'approval' | 'frac' | 'needsRepo'> {
  const manual = s.kind === 'manual';
  return {
    id: s.id,
    name: s.name,
    kind: s.kind,
    skip: s.skip,
    status: s.status,
    session: s.session,
    command: s.command,
    runsOn: s.runsOn || 'once',
    outsideRepo: s.outsideRepo,
    before: s.before === 'approval' ? 'approval' : 'auto',
    results: manual ? [] : s.results?.length ? s.results : defaultResults(),
    maxReturns: s.maxReturns,
    smartScript: s.smartScript,
  };
}

const emptyRun = (branchId: string): StepRun => ({
  branchId,
  state: 'pending',
  loops: 0,
  returns: 0,
  note: '',
  reason: '',
  result: '',
  ok: null,
  route: '',
  runId: '',
  sessionId: '',
  finishedAt: null,
  resumable: false,
  review: null,
  sandbox: null,
});

/** Latest-attempt run of `(step, branch)` in the current pass; runs at or below `since` are
 * history. */
function latestRun(task: Task, stepId: string, branchId: string): StepRun | null {
  const since = task.since[`${stepId}/${branchId}`] ?? 0;
  let best: Task['runs'][number] | null = null;
  for (const r of task.runs) {
    if (r.stepId !== stepId || r.branchId !== branchId || r.attempt <= since) continue;
    if (!best || r.attempt > best.attempt) best = r;
  }
  if (!best) return null;
  return {
    branchId,
    state: best.state,
    loops: best.loops,
    returns: best.returns,
    note: best.note,
    reason: best.outcome?.reason ?? '',
    result: best.outcome?.result ?? '',
    ok: best.outcome?.result ? best.outcome.status !== 'failed' : null,
    route: best.outcome?.route ?? '',
    runId: best.id,
    sessionId: best.sessionId,
    finishedAt: best.finishedAt,
    resumable: best.resumable,
    review: best.review,
    sandbox: best.sandbox,
  };
}

/** Index after done step `i`: the earliest forward route among its runs; no stored route counts
 * as `next`. Mirrors Go `forwardTarget`. */
function forwardTarget(ids: readonly string[], i: number, runs: readonly StepRun[]): number {
  let next = ids.length;
  for (const r of runs) {
    let to = i + 1;
    if (r.route === 'end') to = ids.length;
    else if (r.route && r.route !== 'next') {
      const j = ids.indexOf(r.route);
      if (j > i) to = j;
    }
    next = Math.min(next, to);
  }
  return Math.max(next, i + 1);
}

/** Route path: skipped steps are passed over, a done step moves to its forward target, the first
 * not-done step ends it. Mirrors Go `walkPath`. */
export function walkPath(
  ids: readonly string[],
  steps: readonly { state: StepState; kind: StepKind; skip: boolean; runs: readonly StepRun[] }[],
  entry: number,
): { path: number[]; skipped: boolean[] } {
  const path: number[] = [];
  const skipped = ids.map(() => false);
  let i = Math.max(entry, 0);
  while (i < ids.length) {
    const step = steps[i];
    if (step?.skip) {
      skipped[i] = true;
      i++;
      continue;
    }
    path.push(i);
    if (!step || step.kind === 'manual' || step.state !== 'done') break;
    const next = forwardTarget(ids, i, step.runs);
    for (let j = i + 1; j < next && j < ids.length; j++) skipped[j] = true;
    i = next;
  }
  return { path, skipped };
}

/** The step cannot start until the task has a repo (no branch of any kind); a review or `only`
 * step shows its own text. */
function stepNeedsRepo(i: ProgressInput, s: WorkflowStep, runs: readonly StepRun[]): boolean {
  if (s.outsideRepo || i.task.kind === 'orchestrator') return false;
  if (s.kind === 'manual') return s.session && !i.task.branchIds.length;
  if (s.kind === 'review' || s.runsOn.startsWith('only ')) return false;
  return !runs.length && !i.task.branchIds.length;
}

function buildSteps(i: ProgressInput, workflow: Workflow): StepProgress[] {
  const built = workflow.steps.map((s, idx): StepProgress => {
    const def = stepDef(s);
    const runs =
      s.kind === 'manual'
        ? []
        : stepTargets(
            i,
            s.runsOn,
            s.kind,
            s.outsideRepo,
            latestRun(i.task, s.id, TASK_TARGET) !== null,
          ).map((branchId): StepRun => latestRun(i.task, s.id, branchId) ?? emptyRun(branchId));
    const state = aggregate(runs.map((r) => r.state));
    const frac = runs.length ? runs.reduce((acc, r) => acc + runFraction(r), 0) / runs.length : 0;
    const needsRepo = stepNeedsRepo(i, s, runs);
    return { ...def, n: idx + 1, state, runs, approval: false, frac, needsRepo };
  });
  const entry = entryIndex(i.task, built);
  const { path, skipped } = walkPath(
    built.map((s) => s.id),
    built,
    entry,
  );
  const end = path[path.length - 1] ?? -1;
  return built.map((s, idx) => {
    if (s.skip || skipped[idx]) return { ...s, state: 'skipped', frac: 1 };
    const started = s.runs.some((r) => r.runId !== '');
    const approval =
      s.kind !== 'manual' &&
      s.state === 'pending' &&
      s.before === 'approval' &&
      !started &&
      idx === end &&
      idx !== path[0];
    return { ...s, approval };
  });
}

/** -1 when the entry step is gone from the workflow, as the backend reads it. */
function entryIndex(task: Task, steps: readonly { id: string }[]): number {
  return steps.findIndex((s) => s.id === task.entryStepId);
}

function progressLabel(
  finished: boolean,
  removed: boolean,
  step: StepProgress | null,
  doneSteps: number,
  autoCount: number,
): string {
  if (removed) return t('space.ade.progress.stepRemoved.label');
  if (finished || !step) return t('common.done.status');
  return step.name + (step.kind === 'manual' ? '' : ` ${doneSteps}/${autoCount}`);
}

export function buildTaskProgress(i: ProgressInput): TaskProgress {
  const { task, workflow } = i;
  const finished = task.workflowId !== '' && task.entryStepId === 'done';
  const live = !finished && workflow !== null && task.entryStepId !== '';
  const hasWorkflow = finished || live;
  if (!hasWorkflow) {
    return {
      hasWorkflow: false,
      finished: false,
      step: null,
      stepIndex: -1,
      entryIndex: -1,
      steps: [],
      doneSteps: 0,
      totalSteps: 0,
      bad: false,
      segments: [],
      label: '',
      showBar: false,
      percent: 0,
      tone: 'amber',
      tipRows: [],
    };
  }
  const steps = workflow ? buildSteps(i, workflow) : [];
  const entry = entryIndex(task, steps);
  // A step deleted from a live workflow leaves the task with no current step.
  const removed = !finished && workflow !== null && entry < 0;
  const { path } = removed
    ? { path: [] as number[] }
    : walkPath(
        steps.map((s) => s.id),
        steps,
        entry,
      );
  const idx = finished ? steps.length : (path[path.length - 1] ?? -1);
  const step = !finished && idx >= 0 ? (steps[idx] ?? null) : null;
  const auto = steps.filter((s) => s.kind !== 'manual' && !s.skip);
  const bad = step !== null && (step.state === 'stuck' || step.state === 'failed');
  const doneSteps = auto.filter((s) => s.state === 'done' || s.state === 'skipped').length;
  const frac = auto.length ? auto.reduce((acc, s) => acc + s.frac, 0) / auto.length : 0;
  const segments = steps.map((s, k): StepSegment => {
    let state: StepSegment['state'] = 'todo';
    if (s.state === 'skipped') state = 'skipped';
    else if (k < idx) state = 'done';
    else if (k === idx) state = s.state === 'done' ? 'done' : bad ? 'blocked' : 'current';
    return { id: s.id, name: s.name, kind: s.kind, state };
  });
  const label = progressLabel(finished, removed, step, doneSteps, auto.length);
  const nick = (id: string): string =>
    id === TASK_TARGET
      ? t('space.ade.stepBlock.taskFolder.label')
      : i.repoNick(i.branch(id)?.codeRepoId ?? '');
  return {
    hasWorkflow: true,
    finished,
    step,
    stepIndex: workflow && !finished ? idx : -1,
    entryIndex: workflow && !finished ? entry : -1,
    steps,
    doneSteps,
    totalSteps: auto.length,
    bad,
    segments,
    label,
    showBar: !finished && step !== null && step.kind !== 'manual',
    percent: Math.round(frac * 100),
    tone: finished ? 'green' : bad || removed ? 'red' : 'amber',
    tipRows: steps.map((s, k) => {
      const current = !finished && k === idx;
      let value: string;
      if (s.state === 'skipped') value = t('common.skipped.status');
      else if (s.state === 'done' || k < idx) value = t('common.done.status');
      else if (!current) value = t('space.ade.progress.tip.todo.status');
      else {
        const facts = [
          t(bad ? 'space.common.status.blocked.status' : 'space.ade.progress.tip.current.status'),
          ...(s.kind === 'manual'
            ? []
            : s.runs.map((r) =>
                t('common.withDetail.label', {
                  first: nick(r.branchId),
                  second: runStateLabel(r.state),
                }),
              )),
          ...(s.kind !== 'manual'
            ? [t('space.ade.progress.tip.percent.label', { percent: `${Math.round(frac * 100)}%` })]
            : []),
        ];
        value = facts.reduce((acc, f) => t('common.dotPair.label', { first: acc, second: f }));
      }
      return { id: s.id, label: s.name, value, current };
    }),
  };
}

export type BranchSegState = 'done' | 'running' | 'bad' | 'pending';

export interface BranchProgress {
  segments: BranchSegState[];
  /** `Implement`, `Implement · stuck`, `Tests ↩ sent back`, `Implement ✓`. */
  label: string;
  tone: 'amber' | 'red' | 'green' | 'grey';
  tipRows: ProgressTipRow[];
}

/** One branch's own line while the task is at an automatic step; `null` otherwise. */
export function branchProgress(p: TaskProgress, branchId: string): BranchProgress | null {
  const current = p.step;
  if (!current || current.kind === 'manual') return null;
  const own: { step: StepProgress; run: StepRun }[] = [];
  for (const step of p.steps.slice(Math.max(p.entryIndex, 0))) {
    if (step.state === 'skipped') continue;
    const run = step.runs.find((r) => r.branchId === branchId);
    if (run) own.push({ step, run });
  }
  if (!own.length) return null;
  const segments = own.map(({ run }): BranchSegState => {
    if (run.state === 'done') return 'done';
    if (run.state === 'running' || run.state === 'back' || run.state === 'review') return 'running';
    return run.state === 'stuck' || run.state === 'failed' ? 'bad' : 'pending';
  });
  const pos = own.find(({ run }) => run.state !== 'done');
  let label: string;
  let tone: BranchProgress['tone'] = 'amber';
  if (!pos) {
    label = t('space.ade.progress.stepDone.label', { name: current.name });
    tone = 'green';
  } else if (pos.run.state === 'back') {
    label =
      pos.run.route === 'retry'
        ? t('common.dotPair.label', { first: pos.step.name, second: pos.run.note })
        : t('space.ade.progress.sentBack.label', { step: pos.step.name });
  } else {
    const base = pos.run.loops
      ? t('space.ade.progress.fix.label', { step: pos.step.name, count: pos.run.loops })
      : pos.step.name;
    if (pos.run.state === 'stuck') label = t('space.ade.progress.stuck.label', { step: base });
    else if (pos.run.state === 'failed') label = t('space.common.nameFailed.label', { name: base });
    else if (pos.run.state === 'pending')
      label = t('space.ade.progress.waiting.label', { step: base });
    else label = base;
    if (pos.run.state === 'stuck' || pos.run.state === 'failed') tone = 'red';
    else if (pos.run.state === 'pending') tone = 'grey';
  }
  const tipRows = own.map(({ step, run }): ProgressTipRow => {
    const state = runStateLabel(run.state);
    return {
      id: step.id,
      label: step.name,
      value: run.note ? t('common.dotPair.label', { first: state, second: run.note }) : state,
      current: run === pos?.run,
    };
  });
  return { segments, label, tone, tipRows };
}
