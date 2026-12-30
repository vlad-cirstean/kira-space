import { type MessageKey, t } from '@theme/i18n';
import type { Board, Session, Task } from '../wire';

// What an agent raised on a task: a tool call held for approval, a question, a review request.
// Kira derives no wait of its own.

export type WaitKind = 'approval' | 'question' | 'review requested';

/** Most urgent first; ties break oldest first. */
export const WAIT_RANK: readonly WaitKind[] = ['approval', 'question', 'review requested'];

const KIND_LABEL = {
  approval: 'space.ade.needs.kind.approval.label',
  question: 'common.kind.question.label',
  'review requested': 'space.ade.needs.kind.reviewRequested.label',
} as const satisfies Record<WaitKind, MessageKey>;

export function needsKindLabel(kind: WaitKind): string {
  return t(KIND_LABEL[kind]);
}

export interface NeedsItem {
  id: string;
  kind: WaitKind;
  taskId: string;
  /** The asking session of a question; `''` otherwise. */
  sessionId: string;
  what: string;
  /** The asking branch, for tooltips that already say the kind; `''` when `what` says it all. */
  subject: string;
  ageMs: number | null;
}

/** A waiting agent. */
export function isAsk(n: NeedsItem): boolean {
  return n.kind === 'question';
}

export interface NeedsYouInput {
  board: Pick<Board, 'tasks' | 'branches'>;
  sessions: readonly Session[];
  /** Tasks with a pending agent approval. */
  approvalTaskIds: ReadonlySet<string>;
  nowMs: number;
}

type Extra = Partial<NeedsItem> & Pick<NeedsItem, 'id' | 'taskId' | 'what'>;

function item(kind: WaitKind, o: Extra): NeedsItem {
  return { kind, sessionId: '', subject: '', ageMs: null, ...o };
}

function taskItems(i: NeedsYouInput, task: Task): NeedsItem[] {
  const out: NeedsItem[] = [];
  if (i.approvalTaskIds.has(task.id)) {
    out.push(
      item('approval', {
        id: `approval:${task.id}`,
        taskId: task.id,
        what: t('space.ade.needs.what.approval.label'),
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
  return out;
}

function questionItems(i: NeedsYouInput): NeedsItem[] {
  const taskIds = new Set(i.board.tasks.map((x) => x.id));
  const names = new Map(i.board.branches.map((b) => [b.id, b.name]));
  return i.sessions
    .filter(
      (s) =>
        taskIds.has(s.taskId) &&
        s.mode === 'tui' &&
        s.state === 'running' &&
        s.activity === 'input',
    )
    .map((s) => {
      const branch = s.branchId ? names.get(s.branchId) || t('common.newBranch.label') : '';
      return item('question', {
        id: `question:${s.id}`,
        taskId: s.taskId,
        sessionId: s.id,
        what: branch
          ? t('space.ade.needs.what.question.label', { branch })
          : t('space.ade.needs.what.questionSpec.label'),
        subject: branch,
        ageMs: s.lastActiveAt ? Math.max(0, i.nowMs - s.lastActiveAt) : null,
      });
    });
}

export function buildNeedsYou(i: NeedsYouInput): NeedsItem[] {
  const rank = (k: WaitKind): number => WAIT_RANK.indexOf(k);
  return [...i.board.tasks.flatMap((x) => taskItems(i, x)), ...questionItems(i)].sort(
    (a, b) => rank(a.kind) - rank(b.kind) || (b.ageMs ?? -1) - (a.ageMs ?? -1),
  );
}
