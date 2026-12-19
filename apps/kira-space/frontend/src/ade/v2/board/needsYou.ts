import { joinList, type MessageKey, t } from '@theme/i18n';
import { formatDuration } from '@workbench/behaviour/format';
import { activityKind } from '../activity';
import { toolLabel } from '../details/timelineLine';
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
  | 'uncommitted'
  | 'push pending'
  | 'idle long'
  | 'finished'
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
  'uncommitted',
  'push pending',
  'idle long',
  'finished',
  'worktree unattached',
  'CI running',
  'PR awaiting merge',
  'stale merge',
  'stopped',
];

type WaitTone = 'error' | 'warn' | 'info';

const WAIT_TONE: Record<WaitKind, WaitTone> = {
  'request queued': 'warn',
  'setup failed': 'error',
  approval: 'warn',
  question: 'warn',
  'sandbox blocked': 'warn',
  'review requested': 'warn',
  'CI failed': 'error',
  'rebase pending': 'warn',
  uncommitted: 'warn',
  'push pending': 'warn',
  'idle long': 'warn',
  finished: 'info',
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
  uncommitted: 'Open',
  'push pending': 'Open',
  'idle long': 'Open',
  finished: 'Open',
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
  uncommitted: 'space.ade.needs.kind.uncommitted.label',
  'push pending': 'space.ade.needs.kind.pushPending.label',
  'idle long': 'space.ade.needs.kind.idleLong.label',
  finished: 'space.ade.needs.kind.finished.label',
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

/** Most chips a task shows; the rest fold into `+N`. */
const MAX_STATUS_CHIPS = 3;

/** A busy session with no hook event (tool start or end, notification, stop) for 30 minutes. One
 * tool call (full test suite, build, install) normally ends well within it, so a shorter value
 * flags healthy work. */
const IDLE_LONG_MS = 30 * 60_000;

export interface StatusChip {
  kind: WaitKind;
  tone: WaitTone;
  label: string;
}

/** Distinct wait kinds, most urgent first, capped at `max`; `more` counts the kinds left out.
 * `waits` arrive most urgent first. */
export function statusChips(
  waits: readonly NeedsItem[],
  max = MAX_STATUS_CHIPS,
): { chips: StatusChip[]; more: number } {
  const kinds = [...new Set(waits.map((w) => w.kind))];
  return {
    chips: kinds
      .slice(0, max)
      .map((kind) => ({ kind, tone: WAIT_TONE[kind], label: needsKindLabel(kind) })),
    more: Math.max(0, kinds.length - max),
  };
}

/** What a status chip reads as a whole: the labels of its chips, else the status text. */
export function statusChipLabel(text: string, waits: readonly NeedsItem[]): string {
  const { chips } = statusChips(waits);
  return chips.length ? joinList(chips.map((c) => c.label)) : text;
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
  /** The branch a branch-scoped wait names, for tooltips that already say the kind; `''` when the
   * wait carries more than a branch (`what` then says it). */
  subject: string;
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
    subject: '',
    detail: '',
    ageMs: null,
    ...o,
  };
}

interface Ctx {
  i: NeedsYouInput;
  nameOf(branchId: string): string;
  /** Non-review sessions by branch id. */
  sessionsOf: ReadonlyMap<string, Session[]>;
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

function sessionItems(c: Ctx): NeedsItem[] {
  const taskIds = new Set(c.i.board.tasks.map((t) => t.id));
  const out: NeedsItem[] = [];
  for (const s of c.i.sessions) {
    if (s.purpose === 'review' || !taskIds.has(s.taskId)) continue;
    const base = { taskId: s.taskId, branchId: s.branchId, sessionId: s.id };
    const kind = activityKind(s);
    const running = s.mode === 'tui' && s.state === 'running';
    if (running && s.activity === 'input') {
      out.push(
        item('question', {
          ...base,
          id: `question:${s.id}`,
          what: s.branchId
            ? t('space.ade.needs.what.question.label', { branch: c.nameOf(s.branchId) })
            : t('space.ade.needs.what.questionSpec.label'),
          ageMs: c.age(s.lastActiveAt),
        }),
      );
    }
    if (kind === 'unseen') {
      out.push(
        item('finished', {
          ...base,
          id: `finished:${s.id}`,
          subject: c.nameOf(s.branchId),
          what: t('space.ade.needs.what.finished.label', { branch: c.nameOf(s.branchId) }),
          ageMs: c.age(s.lastActiveAt),
        }),
      );
    }
    const lastSeen = Math.max(s.lastActiveAt, s.lastToolAt ?? 0);
    if (
      running &&
      (kind === 'working' || kind === 'waiting') &&
      c.i.nowMs - lastSeen >= IDLE_LONG_MS
    ) {
      out.push(
        item('idle long', {
          ...base,
          id: `idle:${s.id}`,
          what: t('space.ade.needs.what.idleLong.label', {
            branch: c.nameOf(s.branchId),
            duration: formatDuration(c.i.nowMs - lastSeen),
          }),
          detail: s.lastTool ? toolLabel(s.lastTool) : '',
          ageMs: c.age(lastSeen),
        }),
      );
    }
  }
  return out;
}

function rebaseItem(c: Ctx, b: Branch): NeedsItem | null {
  if (b.basePendingFrom === '') return null;
  return item('rebase pending', {
    id: `rebase:${b.id}`,
    taskId: b.taskId,
    branchId: b.id,
    subject: c.nameOf(b.id),
    what: t('space.ade.needs.what.rebasePending.label', { branch: c.nameOf(b.id) }),
  });
}

/** Dirty files on a branch whose sessions all ended; hand work that never had a session is not
 * "after the session ended". */
function uncommittedItem(c: Ctx, b: Branch): NeedsItem | null {
  if (b.dirty.length === 0) return null;
  const sessions = c.sessionsOf.get(b.id) ?? [];
  if (sessions.length === 0 || sessions.some((s) => s.state === 'running')) return null;
  const last = sessions.reduce((a, s) => (s.lastActiveAt > a.lastActiveAt ? s : a));
  return item('uncommitted', {
    id: `uncommitted:${b.id}`,
    taskId: b.taskId,
    branchId: b.id,
    sessionId: last.id,
    what: t('space.ade.needs.what.uncommitted.label', {
      branch: c.nameOf(b.id),
      count: b.dirty.length,
    }),
    ageMs: c.age(last.lastActiveAt),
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
    subject: c.nameOf(b.id),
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
      subject: vars.branch,
      what: t('space.ade.needs.what.ciFailed.label', vars),
    });
  }
  if (check?.pending) {
    return item('CI running', {
      ...base,
      id: `ci:${b.id}`,
      subject: vars.branch,
      what: t('space.ade.needs.what.ciRunning.label', vars),
    });
  }
  if (cr.state !== 'open') return null;
  return item('PR awaiting merge', {
    ...base,
    id: `pr:${b.id}`,
    subject: vars.branch,
    what: t('space.ade.needs.what.prAwaitingMerge.label', vars),
  });
}

function branchItems(c: Ctx): NeedsItem[] {
  const out: NeedsItem[] = [];
  for (const b of c.i.board.branches) {
    if (b.kind === 'mine') {
      for (const x of [rebaseItem(c, b), uncommittedItem(c, b), pushItem(c, b), prItem(c, b)])
        if (x) out.push(x);
    }
    if (b.setup?.state === 'failed') {
      out.push(
        item('setup failed', {
          id: `setup:${b.id}`,
          taskId: b.taskId,
          branchId: b.id,
          subject: c.nameOf(b.id),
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
  const sessionsOf = new Map<string, Session[]>();
  for (const s of i.sessions) {
    if (s.purpose === 'review' || !s.branchId) continue;
    sessionsOf.set(s.branchId, [...(sessionsOf.get(s.branchId) ?? []), s]);
  }
  const c: Ctx = {
    i,
    sessionsOf,
    nameOf: (id) =>
      id
        ? branches.get(id)?.name || t('common.newBranch.label')
        : t('space.ade.stepBlock.taskFolder.label'),
    age: (at) => (at ? Math.max(0, i.nowMs - at) : null),
  };
  const rank = (k: WaitKind): number => WAIT_RANK.indexOf(k);
  return [
    ...i.board.tasks.flatMap((x) => taskItems(c, x)),
    ...sessionItems(c),
    ...branchItems(c),
  ].sort((a, b) => rank(a.kind) - rank(b.kind) || (b.ageMs ?? -1) - (a.ageMs ?? -1));
}
