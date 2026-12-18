import { type MessageKey, t } from '@theme/i18n';
import { formatDuration } from '@workbench/behaviour/format';
import { prGlyph } from '../pr/prGlyph';
import type { Board, Branch, ChangeRequest, Session, Task } from '../wire';
import { pushState } from './branchState';
import { denialText } from './sandboxChip';
import { orchestratorStartable } from './taskLaunch';

// What a task waits on, derived from facts Kira already holds; no wait is stored.

export type WaitKind =
  | 'request queued'
  | 'setup failed'
  | 'approval'
  | 'question'
  | 'sandbox blocked'
  | 'review requested'
  | 'CI failed'
  | 'rebase pending'
  | 'push pending'
  | 'worktree unattached'
  | 'CI running'
  | 'PR awaiting merge'
  | 'stale merge'
  | 'stopped';

/** Most urgent first; ties break oldest first. */
export const WAIT_RANK: readonly WaitKind[] = [
  'request queued',
  'setup failed',
  'approval',
  'question',
  'sandbox blocked',
  'review requested',
  'CI failed',
  'rebase pending',
  'push pending',
  'worktree unattached',
  'CI running',
  'PR awaiting merge',
  'stale merge',
  'stopped',
];

export type WaitTone = 'error' | 'warn' | 'info';

export const WAIT_TONE: Record<WaitKind, WaitTone> = {
  'request queued': 'warn',
  'setup failed': 'error',
  approval: 'warn',
  question: 'warn',
  'sandbox blocked': 'warn',
  'review requested': 'warn',
  'CI failed': 'error',
  'rebase pending': 'warn',
  'push pending': 'warn',
  'worktree unattached': 'info',
  'CI running': 'info',
  'PR awaiting merge': 'info',
  'stale merge': 'warn',
  stopped: 'info',
};

type NeedsAction = 'Open' | 'Approve' | 'See error' | 'Re-merge' | 'Acknowledge' | 'Attach';

const ACTION: Record<WaitKind, NeedsAction> = {
  'request queued': 'Open',
  'setup failed': 'See error',
  approval: 'Approve',
  question: 'Open',
  'sandbox blocked': 'Acknowledge',
  'review requested': 'Open',
  'CI failed': 'Open',
  'rebase pending': 'Open',
  'push pending': 'Open',
  'worktree unattached': 'Attach',
  'CI running': 'Open',
  'PR awaiting merge': 'Open',
  'stale merge': 'Re-merge',
  stopped: 'Open',
};

const KIND_LABEL = {
  'request queued': 'space.ade.needs.kind.requestQueued.label',
  'setup failed': 'space.ade.needs.kind.setupFailed.label',
  approval: 'space.ade.needs.kind.approval.label',
  question: 'common.kind.question.label',
  'sandbox blocked': 'space.ade.needs.kind.sandboxBlocked.label',
  'review requested': 'space.ade.needs.kind.reviewRequested.label',
  'CI failed': 'space.ade.needs.kind.ciFailed.label',
  'rebase pending': 'space.ade.needs.kind.rebasePending.label',
  'push pending': 'space.ade.needs.kind.pushPending.label',
  'worktree unattached': 'space.ade.needs.kind.worktreeUnattached.label',
  'CI running': 'space.ade.needs.kind.ciRunning.label',
  'PR awaiting merge': 'space.ade.needs.kind.prAwaitingMerge.label',
  'stale merge': 'space.ade.needs.kind.staleMerge.label',
  stopped: 'space.ade.needs.kind.stopped.label',
} as const satisfies Record<WaitKind, MessageKey>;

const ACTION_LABEL = {
  Open: 'common.action.open.label',
  Approve: 'common.action.approve.label',
  'See error': 'space.ade.needs.action.seeError.label',
  'Re-merge': 'space.ade.needs.action.reMerge.label',
  Acknowledge: 'space.ade.needs.action.acknowledge.label',
  Attach: 'common.action.attach.label',
} as const satisfies Record<NeedsAction, MessageKey>;

export function needsKindLabel(kind: WaitKind): string {
  return t(KIND_LABEL[kind]);
}

/** What a status chip shows: its most urgent wait, else the status text. `waits` arrive most urgent
 * first. */
export function statusChipLabel(text: string, waits: readonly NeedsItem[]): string {
  const top = waits[0];
  return top ? needsKindLabel(top.kind) : text;
}

export function needsActionLabel(action: NeedsItem['action']): string {
  return t(ACTION_LABEL[action]);
}

export interface NeedsItem {
  id: string;
  kind: WaitKind;
  action: NeedsAction;
  taskId: string;
  /** `''` for a task-level item (orchestrator, review request, approval). */
  branchId: string;
  sessionId: string;
  what: string;
  /** Extra fact, e.g. `took 1m 12s`; `''` when none. */
  detail: string;
  ageMs: number | null;
  /** The worktree an `Attach` item gives to the task. */
  worktree?: { codeRepoId: string; path: string };
}

/** A waiting agent: the kind that puts a `!` on a card and row. */
export type AskItem = NeedsItem & { kind: 'question'; action: 'Open' };

export function isAsk(n: NeedsItem): n is AskItem {
  return n.kind === 'question';
}

export interface NeedsYouInput {
  board: Pick<Board, 'tasks' | 'branches' | 'unattached'>;
  sessions: readonly Session[];
  /** By branch id. */
  changeRequests: Readonly<Record<string, ChangeRequest>>;
  /** Tasks with a pending agent approval. */
  approvalTaskIds: ReadonlySet<string>;
  nowMs: number;
}

type Extra = Partial<NeedsItem> & Pick<NeedsItem, 'id' | 'taskId' | 'what'>;

function item(kind: WaitKind, o: Extra): NeedsItem {
  return {
    kind,
    action: ACTION[kind],
    branchId: '',
    sessionId: '',
    detail: '',
    ageMs: null,
    ...o,
  };
}

interface Ctx {
  i: NeedsYouInput;
  nameOf(branchId: string): string;
  age(at: number | null | undefined): number | null;
}

function taskItems(c: Ctx, task: Task): NeedsItem[] {
  const out: NeedsItem[] = [];
  for (const w of c.i.board.unattached ?? []) {
    if (!w.candidates.includes(task.id)) continue;
    out.push(
      item('worktree unattached', {
        id: `unattached:${task.id}:${w.path}`,
        taskId: task.id,
        what: t('space.ade.needs.what.worktreeUnattached.label', {
          path: w.path,
          branch: w.branch,
        }),
        ageMs: c.age(w.seenAt),
        worktree: { codeRepoId: w.codeRepoId, path: w.path },
      }),
    );
  }
  if (orchestratorStartable(task) && task.orchestrator.waiting > 0) {
    out.push(
      item('request queued', {
        id: `requests:${task.id}`,
        taskId: task.id,
        what: t('space.ade.needs.what.requestQueued.label', { count: task.orchestrator.waiting }),
      }),
    );
  }
  if (c.i.approvalTaskIds.has(task.id)) {
    out.push(
      item('approval', {
        id: `approval:${task.id}`,
        taskId: task.id,
        what: t('space.ade.needs.what.approval.label'),
      }),
    );
  }
  const d = task.sandboxDenial;
  if (d) {
    out.push(
      item('sandbox blocked', {
        id: `sandbox:${task.id}`,
        taskId: task.id,
        sessionId: d.sessionId,
        what: denialText(d),
        ageMs: c.age(d.at),
      }),
    );
  }
  if (task.needsYou) {
    out.push(
      item('review requested', {
        id: `review:${task.id}`,
        taskId: task.id,
        what: t('space.ade.needs.what.reviewRequested.label'),
      }),
    );
  }
  if (task.reminder) {
    out.push(
      item('stopped', {
        id: `stopped:${task.id}`,
        taskId: task.id,
        what:
          task.reminder.kind === 'sync'
            ? t('space.ade.timeline.kind.stopReminderSync.label')
            : t('space.ade.timeline.kind.stopReminderStep.label', {
                step: task.reminder.step ?? '',
              }),
        ageMs: c.age(task.reminder.at),
      }),
    );
  }
  return out;
}

function questionItems(c: Ctx): NeedsItem[] {
  const taskIds = new Set(c.i.board.tasks.map((t) => t.id));
  return c.i.sessions
    .filter(
      (s) =>
        s.mode === 'tui' &&
        s.state === 'running' &&
        s.activity === 'input' &&
        taskIds.has(s.taskId),
    )
    .map((s) =>
      item('question', {
        id: `question:${s.id}`,
        taskId: s.taskId,
        branchId: s.branchId,
        sessionId: s.id,
        what: s.branchId
          ? t('space.ade.needs.what.question.label', { branch: c.nameOf(s.branchId) })
          : t('space.ade.needs.what.questionSpec.label'),
        ageMs: c.age(s.lastActiveAt),
      }),
    );
}

function rebaseItem(c: Ctx, b: Branch): NeedsItem | null {
  if (b.basePendingFrom === '') return null;
  return item('rebase pending', {
    id: `rebase:${b.id}`,
    taskId: b.taskId,
    branchId: b.id,
    what: t('space.ade.needs.what.rebasePending.label', { branch: c.nameOf(b.id) }),
  });
}

function pushItem(c: Ctx, b: Branch): NeedsItem | null {
  if (b.mergedIntoMain || b.name === '') return null;
  const unpushed = b.upstream === '' && pushState(b) !== 'pushed' && b.ahead > 0;
  if (!(b.upstreamAhead > 0 || unpushed)) return null;
  return item('push pending', {
    id: `push:${b.id}`,
    taskId: b.taskId,
    branchId: b.id,
    what: t('space.ade.needs.what.pushPending.label', { branch: c.nameOf(b.id) }),
  });
}

/** CI and merge waits of the branch's open pull request. */
function prItem(c: Ctx, b: Branch): NeedsItem | null {
  const cr = c.i.changeRequests[b.id];
  if (!cr || (cr.state !== 'open' && cr.state !== 'draft')) return null;
  const check = prGlyph(cr).checks;
  const base = { taskId: b.taskId, branchId: b.id };
  const vars = { branch: c.nameOf(b.id), number: cr.number };
  if (check?.dot === 'error') {
    return item('CI failed', {
      ...base,
      id: `ci:${b.id}`,
      what: t('space.ade.needs.what.ciFailed.label', vars),
    });
  }
  if (check?.pending) {
    return item('CI running', {
      ...base,
      id: `ci:${b.id}`,
      what: t('space.ade.needs.what.ciRunning.label', vars),
    });
  }
  if (cr.state !== 'open') return null;
  return item('PR awaiting merge', {
    ...base,
    id: `pr:${b.id}`,
    what: t('space.ade.needs.what.prAwaitingMerge.label', vars),
  });
}

function branchItems(c: Ctx): NeedsItem[] {
  const out: NeedsItem[] = [];
  for (const b of c.i.board.branches) {
    if (b.kind === 'mine') {
      for (const x of [rebaseItem(c, b), pushItem(c, b), prItem(c, b)]) if (x) out.push(x);
    }
    if (b.setup?.state === 'failed') {
      out.push(
        item('setup failed', {
          id: `setup:${b.id}`,
          taskId: b.taskId,
          branchId: b.id,
          what: t('space.ade.needs.what.setupFailed.label', { branch: c.nameOf(b.id) }),
          detail:
            b.setup.note ||
            (b.setup.finishedAt
              ? t('space.ade.needs.detail.setupTook.label', {
                  duration: formatDuration(b.setup.finishedAt - b.setup.startedAt),
                })
              : ''),
          ageMs: c.age(b.setup.finishedAt),
        }),
      );
    }
    for (const g of b.integration.filter((x) => x.status === 'stale')) {
      out.push(
        item('stale merge', {
          id: `stale:${b.id}:${g.target}`,
          taskId: b.taskId,
          branchId: b.id,
          what: t('space.ade.needs.what.staleMerge.label', {
            branch: c.nameOf(b.id),
            target: g.target,
          }),
        }),
      );
    }
  }
  return out;
}

export function buildNeedsYou(i: NeedsYouInput): NeedsItem[] {
  const branches = new Map(i.board.branches.map((b) => [b.id, b]));
  const c: Ctx = {
    i,
    nameOf: (id) =>
      id
        ? branches.get(id)?.name || t('common.newBranch.label')
        : t('space.ade.stepBlock.taskFolder.label'),
    age: (at) => (at ? Math.max(0, i.nowMs - at) : null),
  };
  const rank = (k: WaitKind): number => WAIT_RANK.indexOf(k);
  return [
    ...i.board.tasks.flatMap((x) => taskItems(c, x)),
    ...questionItems(c),
    ...branchItems(c),
  ].sort((a, b) => rank(a.kind) - rank(b.kind) || (b.ageMs ?? -1) - (a.ageMs ?? -1));
}
