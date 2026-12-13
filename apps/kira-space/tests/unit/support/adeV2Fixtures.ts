import fs from 'node:fs';
import path from 'node:path';
import type { Branch, Plan, Run, Task } from '../../../frontend/src/ade/v2/wire';

export function mkBranch(over: Partial<Branch> & Pick<Branch, 'id' | 'taskId'>): Branch {
  return {
    codeRepoId: 'repo-web',
    name: `feat/${over.id}`,
    kind: 'mine',
    owner: '',
    base: 'main',
    baseBranchId: '',
    baseOwner: '',
    tip: 'aaaaaaa',
    ahead: 1,
    behind: 0,
    upstream: '',
    upstreamAhead: 0,
    upstreamBehind: 0,
    mergedIntoMain: false,
    mergedAt: null,
    worktree: '',
    setup: null,
    integration: [],
    deployments: [],
    conflictsIfRebased: [],
    conflictCheck: 'done',
    conflictCheckReason: '',
    dirty: [],
    dirtyToken: '',
    lastCommitAt: null,
    addedAt: 0,
    origin: '',
    baseMissing: false,
    basePendingFrom: '',
    rebaseInProgress: false,
    ...over,
  };
}

export function mkTask(over: Partial<Task> & Pick<Task, 'id'>): Task {
  return {
    kind: 'task',
    title: '',
    owner: '',
    jira: null,
    hostUrl: '',
    hostLink: null,
    workflowId: '',
    entryStepId: '',
    since: {},
    workflow: null,
    workflowOutdated: false,
    est: '',
    notes: '',
    color: 0,
    branchIds: [],
    runs: [],
    createdAt: 0,
    status: '',
    waitingOn: '',
    done: false,
    handoverIn: null,
    handoverDrafts: [],
    orchestrator: { state: 'none', waiting: 0, restarts: 0 },
    ...over,
  };
}

export function mkRun(over: Partial<Run> & Pick<Run, 'taskId' | 'stepId' | 'branchId'>): Run {
  return {
    id: `${over.taskId}:${over.stepId}:${over.branchId}:${over.attempt ?? 1}`,
    attempt: 1,
    state: 'pending',
    loops: 0,
    returns: 0,
    note: '',
    summary: '',
    sessionId: '',
    exitCode: null,
    startedAt: null,
    finishedAt: null,
    outcome: null,
    purpose: '',
    resumable: false,
    review: null,
    sandbox: null,
    ...over,
  };
}

export function mkPlan(over: Partial<Plan> = {}): Plan {
  return {
    day: {},
    order: [],
    queuedAfter: {},
    unpushed: {},
    backlog: [],
    orderRev: 'rev-1',
    ...over,
  };
}

/**
 * Loads `tests/fixtures/ade-v2/<name>.json` typed as its wire shape; the cast lives here, the Go
 * decode test guards the shape.
 */
export function loadFixture<T>(name: string): T {
  const file = path.join(import.meta.dir, '../../fixtures/ade-v2', `${name}.json`);
  return JSON.parse(fs.readFileSync(file, 'utf8')) as T;
}
