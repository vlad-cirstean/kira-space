import { type MessageKey, t } from '@theme/i18n';
import type { TextPart } from '@theme/varText';
import { formatCompactDuration } from '@workbench/behaviour/format';
import type { Branch, Plan, Task } from '../wire';
import { type BranchGraph, shortBranchName } from './branchGraph';
import { upstreamName } from './branchState';
import { branchParts } from './catalogParts';
import { type RebaseAct, rebaseActs } from './rebaseActions';
import type { StatusLabel } from './status';

// Task tag and branch tag + action: first-match tables.

export type Tone = 'amber' | 'red' | 'green' | 'blue' | 'purple' | 'grey';

export type TaskTagKind = 'status' | 'merged' | 'noTracking' | 'review';

export interface TaskCell {
  /** `asText`: the status cell already shows this tag as text, so the head draws no glyph. */
  tag: { kind: TaskTagKind; label: string; tone?: Tone; tip: string; asText?: boolean };
}

export interface TaskCellInput {
  task: Task;
  status: StatusLabel;
  branches: readonly Branch[];
}

export function taskCell(i: TaskCellInput): TaskCell | null {
  const { task } = i;
  if (task.kind === 'review') {
    return {
      tag: {
        kind: 'review',
        label: t('common.review.label'),
        tone: 'blue',
        tip: t('space.ade.taskPanel.reviewNote.body', {
          owner: task.owner || t('space.ade.taskPanel.someone.label'),
        }),
      },
    };
  }
  if (task.kind === 'parked') {
    return {
      tag: {
        kind: 'noTracking',
        label: t('space.ade.board.noTracking.label'),
        tone: 'grey',
        tip: t('space.ade.board.taskParked.tooltip'),
      },
    };
  }
  const mine = i.branches.filter((b) => b.kind === 'mine');
  const allMerged = mine.length > 0 && mine.every((b) => b.mergedIntoMain);
  if (task.done || allMerged) {
    return {
      tag: {
        kind: 'merged',
        label: allMerged ? t('common.merged.status') : t('common.done.status'),
        tone: 'purple',
        tip: allMerged
          ? t('space.ade.board.taskMerged.tooltip')
          : t('space.ade.board.taskDone.tooltip'),
      },
    };
  }
  return {
    tag: { kind: 'status', label: i.status.text, tone: 'grey', tip: '', asText: true },
  };
}

export type BranchActionKind =
  | 'seeError'
  | 'forcePush'
  | 'rebase'
  | 'queue'
  | 'changeBase'
  | 'abortRebase'
  | 'start';

export interface BranchAction {
  kind: BranchActionKind;
  label: string;
  tip: string;
  tipParts?: readonly TextPart[];
  disabled?: boolean;
  /** `rebase` / `queue` / `changeBase` / `abortRebase`: what the button runs. */
  act?: RebaseAct;
}

export type BranchTagKind =
  | 'worktreeBusy'
  | 'worktreeFailed'
  | 'notCreated'
  | 'preparing'
  | 'setupFailed'
  | 'merged'
  | 'parked'
  | 'review'
  | 'reviewConflict'
  | 'rebasePending'
  | 'rebaseInProgress'
  | 'baseMissing'
  | 'conflict'
  | 'rebaseConflicts'
  | 'notPushed'
  | 'remoteAhead'
  | 'behind'
  | 'sharesFiles'
  | 'waiting'
  | 'baseAttention'
  | 'checking'
  | 'checkFailed'
  | 'clean';

export interface BranchTag {
  kind: BranchTagKind;
  label: string;
  tone: Tone;
  tip: string;
  /** The tip with its base names as variables, when it names any. */
  tipParts?: readonly TextPart[];
  actions: BranchAction[];
  since?: number;
}

export function tagLabel(tag: { label: string; since?: number }, nowMs: number): string {
  return tag.since === undefined
    ? tag.label
    : t('space.ade.board.branchTag.preparing.label', {
        duration: formatCompactDuration(nowMs - tag.since),
      });
}

export interface BranchTagInput {
  branch: Branch;
  graph: BranchGraph;
  plan: Pick<Plan, 'unpushed'>;
  /** `TimelineView.after`: earlier-merging branch this one shares files with. */
  after: ReadonlyMap<string, { id: string; file: string }>;
  nowMs: number;
  /** The branch ever had a session (running or stopped). */
  hadSession: boolean;
  /** Short name of the repo's main branch, `''` when unresolved. */
  mainName: string;
}

type Rule = (i: BranchTagInput) => BranchTag | null;

const tag = (
  kind: BranchTagKind,
  label: string,
  tone: Tone,
  tip: string,
  actions: BranchAction[] = [],
): BranchTag => ({
  kind,
  label,
  tone,
  tip,
  actions,
});

function nameOf(i: BranchTagInput, id: string): string {
  return i.graph.byBranch.get(id)?.name ?? id;
}

function rootIsMain(i: BranchTagInput): boolean {
  const p = i.graph.parentOf.get(i.branch.id);
  return p === undefined || i.graph.byBranch.get(p)?.kind !== 'mine';
}

function baseLabel(i: BranchTagInput): string {
  const b = i.branch;
  return b.baseBranchId === '' && (b.base === '' || b.base === i.mainName) ? 'main' : b.base;
}

function rebaseConflict(i: BranchTagInput): string[] {
  return i.branch.conflictCheck === 'done' ? i.branch.conflictsIfRebased : [];
}

const worktreeOpTag: Rule = (i) =>
  !i.branch.worktreeOp
    ? null
    : tag(
        'worktreeBusy',
        t(
          i.branch.worktreeOp === 'creating'
            ? 'space.ade.board.branchTag.worktreeCreating.label'
            : 'space.ade.board.branchTag.worktreeRemoving.label',
        ),
        'blue',
        t(
          i.branch.worktreeOp === 'creating'
            ? 'space.ade.board.branchTag.worktreeCreating.tooltip'
            : 'space.ade.board.branchTag.worktreeRemoving.tooltip',
        ),
      );

const worktreeFailed: Rule = (i) =>
  !i.branch.worktreeError
    ? null
    : tag(
        'worktreeFailed',
        t('space.ade.board.branchTag.worktreeFailed.label'),
        'red',
        i.branch.worktreeError,
      );

const notCreated: Rule = (i) =>
  i.branch.name === ''
    ? tag(
        'notCreated',
        t('space.ade.board.branchTag.notCreated.label'),
        'grey',
        t('space.ade.board.branchTag.notCreated.tooltip'),
      )
    : null;

const preparing: Rule = (i) => {
  const s = i.branch.setup;
  if (s?.state !== 'running') return null;
  return {
    ...tag(
      'preparing',
      t('space.ade.board.branchTag.preparing.label', {
        duration: formatCompactDuration(i.nowMs - s.startedAt),
      }),
      'blue',
      t('space.ade.board.branchTag.preparing.tooltip'),
    ),
    since: s.startedAt,
  };
};

const setupFailed: Rule = (i) =>
  i.branch.setup?.state === 'failed'
    ? tag(
        'setupFailed',
        t('space.ade.needs.kind.setupFailed.label'),
        'red',
        i.branch.setup.note || t('space.ade.board.branchTag.setupFailed.tooltip'),
        [
          {
            kind: 'seeError',
            label: t('space.ade.needs.action.seeError.label'),
            tip: t('space.ade.board.branchTag.setupLog.tooltip'),
          },
        ],
      )
    : null;

const merged: Rule = (i) =>
  i.branch.mergedIntoMain
    ? tag(
        'merged',
        t('common.merged.status'),
        'purple',
        t('space.ade.board.branchTag.merged.tooltip'),
      )
    : null;

const parked: Rule = (i) =>
  i.branch.kind === 'parked'
    ? tag(
        'parked',
        t('space.ade.board.noTracking.label'),
        'grey',
        t('space.ade.board.branchTag.parked.tooltip'),
      )
    : null;

const review: Rule = (i) => {
  if (i.branch.kind !== 'review') return null;
  const conf = i.graph.conflicts.get(i.branch.id)?.[0];
  return conf
    ? tag(
        'reviewConflict',
        t('space.ade.board.branchTag.conflict.label'),
        'red',
        t('space.ade.board.branchTag.reviewOverlap.tooltip', {
          branch: nameOf(i, conf.with),
          files: conf.files.join(', '),
        }),
      )
    : tag(
        'review',
        t('common.review.label'),
        'blue',
        t('space.ade.board.branchTag.review.tooltip'),
      );
};

const conflict: Rule = (i) => {
  const conf = i.graph.conflicts.get(i.branch.id)?.[0];
  if (!conf) return null;
  const name = nameOf(i, conf.with);
  return tag(
    'conflict',
    t('space.ade.board.branchTag.conflict.label'),
    'red',
    t('space.ade.rebase.conflictWith.tooltip', { base: name, files: conf.files.join(', ') }),
    actsOf(i, 'queue'),
  );
};

const SHORT = {
  rebase: 'common.rebase.label',
  queue: 'space.ade.rebase.queueAfterShort.label',
  changeBase: 'space.ade.rebase.changeBase.label',
  abortRebase: 'space.ade.rebase.abort.label',
} as const satisfies Record<RebaseAct['kind'], MessageKey>;

function actionOf(act: RebaseAct): BranchAction {
  const label =
    act.kind === 'rebase' && act.isRetry ? t('space.ade.rebase.retry.label') : t(SHORT[act.kind]);
  return {
    kind: act.kind,
    label,
    tip: plain(act.tip),
    tipParts: act.tip,
    disabled: act.disabled,
    act,
  };
}

const plain = (parts: readonly TextPart[]): string =>
  parts.map((p) => (typeof p === 'string' ? p : p.value)).join('');

function actsOf(i: BranchTagInput, ...ids: string[]): BranchAction[] {
  return rebaseActs({
    branch: i.branch,
    graph: i.graph,
    after: i.after,
    mainName: i.mainName,
  })
    .filter((a) => ids.includes(a.id))
    .map(actionOf);
}

const rebasePending: Rule = (i) => {
  const b = i.branch;
  if (b.kind !== 'mine' || b.basePendingFrom === '') return null;
  const parts: TextPart[] = branchParts('space.ade.board.branchTag.rebasePendingNote.hint', {
    from: b.basePendingFrom,
    to: b.base,
  });
  return {
    ...tag(
      'rebasePending',
      t('space.ade.board.branchTag.rebasePending.label'),
      'amber',
      plain(parts),
      actsOf(i, 'rebase-retry', 'abort-rebase'),
    ),
    tipParts: parts,
  };
};

const rebaseInProgress: Rule = (i) =>
  i.branch.kind === 'mine' && i.branch.rebaseInProgress
    ? tag(
        'rebaseInProgress',
        t('space.ade.board.branchTag.rebaseInProgress.label'),
        'amber',
        t('space.ade.board.branchTag.rebaseInProgress.tooltip'),
        actsOf(i, 'abort-rebase'),
      )
    : null;

const baseMissing: Rule = (i) => {
  const b = i.branch;
  if (b.kind !== 'mine' || !b.baseMissing) return null;
  const parts = branchParts('space.ade.board.branchTag.baseMissing.tooltip', { base: b.base });
  return {
    ...tag(
      'baseMissing',
      t('space.ade.board.branchTag.baseMissing.label'),
      'red',
      plain(parts),
      actsOf(i, 'change-base'),
    ),
    tipParts: parts,
  };
};

const rebaseConflicts: Rule = (i) => {
  const paths = rebaseConflict(i);
  if (!paths.length) return null;
  const base = baseLabel(i);
  return tag(
    'rebaseConflicts',
    t('space.ade.board.branchTag.conflict.label'),
    'red',
    t('space.ade.board.branchTag.rebaseConflicts.tooltip', { base, files: paths.join(', ') }),
    actsOf(i, 'rebase-base', 'rebase-self'),
  );
};

const notPushed: Rule = (i) =>
  i.plan.unpushed[i.branch.id]
    ? tag(
        'notPushed',
        t('space.ade.board.branchTag.notPushed.label'),
        'amber',
        t('space.ade.board.branchTag.notPushed.tooltip'),
        [
          {
            kind: 'forcePush',
            label: t('common.forcePush.label'),
            tip: 'git push --force-with-lease',
          },
        ],
      )
    : null;

const remoteAhead: Rule = (i) =>
  i.branch.upstreamBehind > 0
    ? tag(
        'remoteAhead',
        t('space.ade.board.branchTag.remoteAhead.label', {
          count: i.branch.upstreamBehind,
          upstream: upstreamName(i.branch),
        }),
        'amber',
        t('space.ade.board.branchTag.remoteAhead.tooltip', {
          count: i.branch.upstreamBehind,
          upstream: upstreamName(i.branch),
        }),
      )
    : null;

const behindMain: Rule = (i) =>
  rootIsMain(i) && i.branch.behind > 0
    ? tag(
        'behind',
        t('space.ade.board.branchTag.behind.label', {
          behind: i.branch.behind,
          base: baseLabel(i),
        }),
        'amber',
        t('space.ade.board.branchTag.behind.tooltip', {
          count: i.branch.behind,
          base: baseLabel(i),
        }),
        actsOf(i, 'rebase-base'),
      )
    : null;

const sharesFiles: Rule = (i) => {
  const a = i.after.get(i.branch.id);
  if (!a) return null;
  const name = nameOf(i, a.id);
  return tag(
    'sharesFiles',
    t('space.ade.board.branchTag.sharesFiles.label', { branch: shortBranchName(name) }),
    'amber',
    t('space.ade.board.branchTag.sharesFiles.tooltip', { file: a.file, branch: name }),
    actsOf(i, 'rebase-onto'),
  );
};

const waitingOnReview: Rule = (i) => {
  const pid = i.graph.parentOf.get(i.branch.id);
  const p = pid === undefined ? undefined : i.graph.byBranch.get(pid);
  return p?.kind === 'review'
    ? tag(
        'waiting',
        t('space.ade.board.branchTag.waiting.label', { owner: p.owner }),
        'blue',
        t('space.ade.board.branchTag.waiting.tooltip', { branch: p.name }),
      )
    : null;
};

const baseNeedsAttention: Rule = (i) => {
  const anc = i.graph.ancestors(i.branch.id).map((id) => i.graph.byBranch.get(id));
  const conflicted = anc.some(
    (a) =>
      a &&
      ((i.graph.conflicts.get(a.id)?.length ?? 0) > 0 ||
        (a.conflictCheck === 'done' && a.conflictsIfRebased.length > 0)),
  );
  const label = conflicted
    ? t('space.ade.board.branchTag.baseConflict.label')
    : anc.some((a) => (a?.behind ?? 0) > 0)
      ? t('space.ade.board.branchTag.baseBehind.label')
      : '';
  return label
    ? tag('baseAttention', label, 'amber', t('space.ade.board.branchTag.baseAttention.tooltip'))
    : null;
};

const checking: Rule = (i) =>
  i.branch.conflictCheck === 'checking' || i.graph.pairChecking.has(i.branch.id)
    ? tag(
        'checking',
        t('space.ade.board.branchTag.checking.loading'),
        'grey',
        t('space.ade.board.branchTag.checking.tooltip'),
      )
    : null;

const checkFailed: Rule = (i) =>
  i.branch.conflictCheck === 'failed'
    ? tag(
        'checkFailed',
        t('space.ade.board.branchTag.checkFailed.label'),
        'amber',
        i.branch.conflictCheckReason || t('space.ade.board.branchTag.checkFailed.label'),
      )
    : null;

// Above notPushed, behindMain and sharesFiles: shared files are filled independently of a failed
// check, so "merges after it" would read as resolved.
const pairCheckFailed: Rule = (i) =>
  i.graph.pairFailed.has(i.branch.id)
    ? tag(
        'checkFailed',
        t('space.ade.board.branchTag.checkFailed.label'),
        'amber',
        t('space.ade.board.branchTag.pairCheckFailed.tooltip'),
      )
    : null;

const clean: Rule = () =>
  tag(
    'clean',
    t('space.ade.board.branchTag.clean.label'),
    'green',
    t('space.ade.board.branchTag.clean.tooltip'),
  );

// First match wins; `clean` is the unconditional last rung.
const BRANCH_RULES: readonly Rule[] = [
  worktreeOpTag,
  worktreeFailed,
  notCreated,
  preparing,
  setupFailed,
  merged,
  parked,
  review,
  rebasePending,
  rebaseInProgress,
  baseMissing,
  conflict,
  rebaseConflicts,
  pairCheckFailed,
  notPushed,
  remoteAhead,
  behindMain,
  sharesFiles,
  waitingOnReview,
  baseNeedsAttention,
  checking,
  checkFailed,
  clean,
];

export function branchTag(i: BranchTagInput): BranchTag {
  let result: BranchTag = tag('clean', t('space.ade.board.branchTag.clean.label'), 'green', '');
  for (const rule of BRANCH_RULES) {
    const found = rule(i);
    if (found) {
      result = found;
      break;
    }
  }
  const b = i.branch;
  const setupOk = b.setup === null || b.setup.state === 'ready';
  if (b.kind === 'mine' && b.name !== '' && !b.mergedIntoMain && !i.hadSession && setupOk) {
    result.actions.push({
      kind: 'start',
      label: t('common.action.start.label'),
      tip: t('space.ade.board.branchTag.start.tooltip'),
    });
  }
  return result;
}
