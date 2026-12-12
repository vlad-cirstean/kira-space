import { beforeAll, describe, expect, test } from 'bun:test';
import { useClaudeAgentText } from '@workbench/testing/unit/claudeAgentText';
import { branchTag, taskCell } from '../../frontend/src/ade/v2/board/actions';
import { baseMarker } from '../../frontend/src/ade/v2/board/baseMarker';
import { buildBranchGraph } from '../../frontend/src/ade/v2/board/branchGraph';
import { branchLine2 } from '../../frontend/src/ade/v2/board/labels';
import { buildNeedsYou, WAIT_RANK } from '../../frontend/src/ade/v2/board/needsYou';
import { buildTaskProgress, type TaskProgress } from '../../frontend/src/ade/v2/board/progress';
import { shelfOf } from '../../frontend/src/ade/v2/board/shelf';
import { blocked as isBlocked, statusOf } from '../../frontend/src/ade/v2/board/status';
import { buildTimeline, type TimelineView } from '../../frontend/src/ade/v2/board/timeline';
import type {
  Board,
  Branch,
  ChangeRequest,
  ChangeRequestsResult,
  Pair,
  ReposResult,
  SessionsResult,
  Task,
  Workflow,
  WorkflowsResult,
} from '../../frontend/src/ade/v2/wire';
import { loadFixture, mkBranch, mkPlan, mkRun, mkStep, mkTask } from './support/adeV2Fixtures';
import { type MockupComponent, runMockupV2 } from './support/mockupV2Oracle';

// Parity with the mockup's renderVals() after four normalizations: stuck run, recomputed conflict
// pairs, fixed now, dropped tk01 session. Divergences live in DIVERGENCE.

const NOW = 1790067000000 + 220_000;
const TODAY = '2026-09-22';
const SETTINGS = {
  historyDays: 14,
  offDays: [] as string[],
  workWeekendDays: [] as string[],
  workdayHours: 6,
  spanDayShare: 0.5,
  headlessSettingSources: 'all' as const,
};

// Product words differ from the mockup's only by sentence case and dropped glyphs: compare
// lowercased.
const REWORD: [RegExp, string][] = [
  [/^↓(\d+) (.+)$/, '$1 behind $2'],
  [/^↻ (.+)$/, 'after $1'],
  [/^⏳ (.+)$/, 'waits for $1'],
  [/^▶ (?!run$|start$)(.+)$/i, 'start $1'],
];
const plain = (v: string): string => {
  let r = v;
  for (const [re, to] of REWORD) r = r.replace(re, to);
  return r
    .replace(/[←-⯿]️?/gu, '')
    .replace(/\s+/g, ' ')
    .trim();
};
const lc = (v: string | undefined) => (v === undefined ? v : plain(v).toLowerCase());
const lcAll = (v: readonly string[]) => v.map((x) => plain(x).toLowerCase());

const DIVERGENCE: Record<string, { mockup: string; ours: string; why: string }> = {
  b_deps: { mockup: 'CI failing', ours: 'Clean', why: 'D9: no CI badge' },
};

const ACTION_DIVERGENCE = { mockup: 'done ›', ours: 'next stage ›' };

/** 7-day window; later mockup bands fold into Later. */
const WINDOW_DIVERGENCE = { windowDays: 7, why: 'P401: 7-day window; later days fold into Later' };

const TAIL_LABEL = 'Further out';

let board: Board;
let sessions: SessionsResult;
let workflows: Workflow[];
let nicks: Map<string, string>;
let oracle: MockupComponent;
let timeline: TimelineView;
let progress: Map<string, TaskProgress>;

const ORACLE_PAIRS: Pair[] = [
  {
    a: 'b_bill',
    b: 'b_sara',
    shared: ['src/payments/client.ts', 'src/payments/invoice.ts'],
    conflicts: ['src/payments/client.ts', 'src/payments/invoice.ts'],
  },
  { a: 'b_billdash', b: 'b_notif', shared: ['src/ui/nav/Sidebar.tsx'], conflicts: [] },
  {
    a: 'b_li',
    b: 'b_search',
    shared: ['src/search/schema.ts'],
    conflicts: ['src/search/schema.ts'],
  },
  { a: 'b_search', b: 'b_deps', shared: ['package.json'], conflicts: [] },
];

function normalizeBoard(raw: Board, sess: SessionsResult): Board {
  const runs = (t: Board['tasks'][number]) =>
    t.runs.map((r) => {
      const stuck = sess.sessions.some(
        (s) =>
          s.mode === 'headless' &&
          s.state === 'running' &&
          s.activity === 'input' &&
          s.taskId === t.id &&
          s.branchId === r.branchId &&
          s.stepId === r.stepId,
      );
      return r.state === 'running' && stuck ? { ...r, state: 'stuck' as const } : r;
    });
  return { ...raw, tasks: raw.tasks.map((t) => ({ ...t, runs: runs(t) })), pairs: ORACLE_PAIRS };
}

beforeAll(() => {
  useClaudeAgentText();
  const rawSessions = loadFixture<SessionsResult>('sessions');
  sessions = { sessions: rawSessions.sessions.filter((s) => s.id !== 'tk01') };
  board = normalizeBoard(loadFixture<Board>('board'), sessions);
  workflows = loadFixture<WorkflowsResult>('workflows').workflows.flatMap((w) =>
    w.workflow && w.error === null ? [w.workflow] : [],
  );
  nicks = new Map(
    loadFixture<ReposResult>('repos').repos.map((r) => [r.codeRepoId, r.nickname || r.name]),
  );
  oracle = runMockupV2();
  const nick = (id: string) => nicks.get(id) ?? id;
  timeline = buildTimeline({
    board,
    history: [],
    settings: SETTINGS,
    today: TODAY,
    localDayOf: (ms) => new Date(ms).toISOString().slice(0, 10),
    repoLabel: nick,
    showAllItems: true,
    showHistory: false,
  });
  const byBranch = new Map(board.branches.map((b) => [b.id, b]));
  progress = new Map(
    board.tasks.map((t) => [
      t.id,
      buildTaskProgress({
        task: t,
        workflow: workflows.find((w) => w.id === t.workflowId) ?? null,
        branch: (id) => byBranch.get(id),
        repoNick: nick,
      }),
    ]),
  );
});

const nick = (id: string) => nicks.get(id) ?? id;
const hoursOf = (sub: string): number => Number.parseFloat(sub) || 0;
const estHours = (est: string): number => {
  const m = /^(\d+(?:\.\d+)?)(d|h)$/.exec(est);
  return m ? Number(m[1]) * (m[2] === 'd' ? SETTINGS.workdayHours : 1) : 0;
};

function windowedBands(): MockupComponent[] {
  const dayOf = (b: MockupComponent): number | null => {
    const m = /^aq-day-(\d+)$/.exec(b.domId);
    return m ? Number(m[1]) : null;
  };
  const isFolded = (b: MockupComponent) => (dayOf(b) ?? -1) >= WINDOW_DIVERGENCE.windowDays;
  const folded = oracle.bands.filter(isFolded);
  expect(folded.length).toBeGreaterThan(0);
  const kept = oracle.bands.filter((b: MockupComponent) => !isFolded(b));
  return kept.flatMap((b: MockupComponent) => {
    if (!b.isLater) return [b];
    const all = [...folded.flatMap((x: MockupComponent) => x.tasks), ...b.tasks];
    const tasks = all.filter((x: MockupComponent) => shelfOf(board, x.id) === 'plan');
    if (!tasks.length) return [];
    const shelved = all.filter((x: MockupComponent) => !tasks.includes(x));
    const hours =
      [...folded, b].reduce((n, x) => n + hoursOf(x.sub), 0) -
      shelved.reduce((n: number, x: MockupComponent) => n + estHours(x._t.est), 0);
    return [{ ...b, label: TAIL_LABEL, tasks, sub: hours ? `${hours}h` : '' }];
  });
}

const boxes = (): MockupComponent[] => oracle.bands.flatMap((b: MockupComponent) => b.tasks);
const boxOf = (id: string): MockupComponent => boxes().find((b) => b.id === id);

describe('timeline', () => {
  test('bands list the same days, labels and hours', () => {
    const ours = timeline.bands.map((b) => [b.label, b.hours ? `${b.hours}h` : '']);
    const theirs = windowedBands().map((b: MockupComponent) => [
      b.label,
      b.sub === 'off' ? '' : b.sub,
    ]);
    expect(ours).toEqual(theirs);
  });

  test('tasks fall in the same order within every band', () => {
    expect(timeline.bands.flatMap((b) => b.taskIds)).toEqual(
      windowedBands()
        .flatMap((b: MockupComponent) => b.tasks)
        .map((b: MockupComponent) => b.id),
    );
  });

  test('overflow and overdue flags agree', () => {
    const ours = timeline.bands.map((b) => [
      b.overflowTaskIds.length > 0,
      b.overdueTaskIds.length > 0,
    ]);
    const theirs = windowedBands().map((b: MockupComponent) => [b.isOver, b.isOverdue]);
    expect(ours).toEqual(theirs);
  });
});

describe('per task', () => {
  const tasks = () => board.tasks.filter((t) => t.kind !== 'review');

  const cellOf = (taskId: string) => {
    const t = board.tasks.find((x) => x.id === taskId);
    if (!t) throw new Error(taskId);
    const branches = t.branchIds.flatMap((id) => board.branches.filter((b) => b.id === id));
    const p = progress.get(t.id) as TaskProgress;
    const status = statusOf(t);
    const blocked = isBlocked(t, p, branches);
    return {
      status: blocked ? 'Blocked' : status.text,
      cell: taskCell({
        task: t,
        progress: p,
        status,
        blocked,
        branches,
        sessions: sessions.sessions.filter((s) => s.taskId === t.id),
      }),
    };
  };

  test('status chip and step action equal the mockup', () => {
    for (const t of tasks()) {
      const box = boxOf(t.id);
      const { cell } = cellOf(t.id);
      // A status tag is the task's free text now, not the mockup's derived name.
      if (!cell?.tag.asText)
        expect([t.id, lc(cell?.tag.label)]).toEqual([t.id, lc(box.cells[0].tag)]);
      const expected = lcAll(box.cells[0].btns.map((b: MockupComponent) => b.label)).map((l) =>
        l === ACTION_DIVERGENCE.mockup ? ACTION_DIVERGENCE.ours : l,
      );
      expect([t.id, lcAll(cell?.action ? [cell.action.label] : [])]).toEqual([t.id, expected]);
    }
  });

  test('bar visibility equals the mockup and the label names the current step', () => {
    for (const t of tasks().filter((x) => x.kind === 'task')) {
      const p = progress.get(t.id) as TaskProgress;
      expect([t.id, p.showBar]).toEqual([t.id, boxOf(t.id).rows[0].phase.showBar]);
      expect(p.segments.length).toBe(p.steps.length);
      expect([t.id, p.label.startsWith(p.step?.name ?? 'Done')]).toEqual([t.id, true]);
    }
  });
});

const flat = (parts: readonly (string | { value: string })[]): string =>
  parts.map((p) => (typeof p === 'string' ? p : p.value)).join('');

describe('per branch', () => {
  const byBranch = () => new Map(board.branches.map((b) => [b.id, b]));

  function oracleRow(taskId: string, b: Branch): { row: MockupComponent; cell: MockupComponent } {
    const box = boxOf(taskId);
    const offset = box.rows[0].isTask ? 1 : 0;
    const rows: MockupComponent[] = box.rows.slice(offset);
    const hits = rows
      .map((row, i) => ({ row, cell: box.cells[offset + i] }))
      .filter(
        ({ row }) => row.label === (b.name || 'new branch') && row.repo === nick(b.codeRepoId),
      );
    expect(hits).toHaveLength(1);
    return hits[0] as { row: MockupComponent; cell: MockupComponent };
  }

  test('tag, tone-independent label and actions equal the mockup', () => {
    for (const t of board.tasks) {
      for (const id of t.branchIds) {
        const b = byBranch().get(id) as Branch;
        const { cell } = oracleRow(t.id, b);
        const ours = branchTag({
          branch: b,
          graph: timeline.graph,
          plan: board.plan,
          after: timeline.after,
          runs: [],
          nowMs: NOW,
          hadSession: sessions.sessions.some((s) => s.branchId === b.id),
          mainName: 'main',
        });
        const expected = DIVERGENCE[b.id];
        if (expected) {
          expect([b.id, cell.tag]).toEqual([b.id, expected.mockup]);
          expect([b.id, ours.label]).toEqual([b.id, expected.ours]);
          continue;
        }
        expect([b.id, lc(ours.label)]).toEqual([b.id, lc(cell.tag)]);
        expect([b.id, lcAll(ours.actions.map((a) => a.label))]).toEqual([
          b.id,
          lcAll(cell.btns.map((x: MockupComponent) => x.label)),
        ]);
      }
    }
  });

  test('rows come in the same order', () => {
    for (const t of board.tasks) {
      const box = boxOf(t.id);
      const rows: MockupComponent[] = box.rows.slice(box.rows[0].isTask ? 1 : 0);
      const ours = timeline
        .branchRows(t.id)
        .map((r) => byBranch().get(r.id) as Branch)
        .map((b) => `${b.name || 'new branch'}|${nick(b.codeRepoId)}`);
      expect([t.id, ours]).toEqual([t.id, rows.map((r) => `${r.label}|${r.repo}`)]);
    }
  });

  test('base marker label and tone equal the mockup', () => {
    for (const t of board.tasks) {
      for (const id of t.branchIds) {
        const b = byBranch().get(id) as Branch;
        const { row } = oracleRow(t.id, b);
        const m = baseMarker(b, timeline.graph, 'main');
        expect([b.id, flat(m?.label ?? [])]).toEqual([b.id, row.baseLabel]);
        if (m) {
          expect([b.id, m.tone === 'blue']).toEqual([b.id, row.baseStyle.includes('#93b6ff')]);
          expect([b.id, lc(flat(m.tip))]).toEqual([b.id, lc(row.baseTip)]);
        }
      }
    }
  });
});

describe('branch second line', () => {
  test('context, merged and deployed chips equal the mockup', () => {
    const prs = loadFixture<ChangeRequestsResult>('change-requests');
    for (const t of board.tasks) {
      for (const b of t.branchIds.flatMap((id) => board.branches.filter((x) => x.id === id))) {
        const box = boxOf(t.id);
        const offset = box.rows[0].isTask ? 1 : 0;
        const i = box.rows
          .slice(offset)
          .findIndex(
            (r: MockupComponent) =>
              r.label === (b.name || 'new branch') && r.repo === nick(b.codeRepoId),
          );
        const row = box.rows[offset + i];
        const line = branchLine2(b, timeline.graph, prs.branches[b.id]?.title ?? '');
        const pick = (c: { label: string; tip: string }) => [
          c.label,
          c.tip
            .replace('. Right-click to re-merge.', '')
            .replace(
              /^stale in (\S+): has changes not in \S+$/i,
              'stale in $1, missing changes of this branch',
            )
            .replace(/^(\S+): deployed sha unknown$/i, 'deployed sha of $1 unknown')
            .toLowerCase(),
        ];
        const sub = row.hasSub ? row.sub.replace(/^no branch yet · from /i, 'forks from ') : '';
        expect([b.id, lc(line.context)]).toEqual([b.id, lc(sub)]);
        expect([b.id, line.merged.map(pick)]).toEqual([b.id, row.into.map(pick)]);
        expect([b.id, line.deployed.map(pick)]).toEqual([b.id, row.deploys.map(pick)]);
      }
    }
  });
});

describe('Task waits', () => {
  const NOW_MS = 10_000;
  const waits = (over: {
    task?: Partial<Task>;
    branch?: Partial<Branch>;
    cr?: Partial<ChangeRequest>;
    approvals?: string[];
  }) => {
    const t = mkTask({ id: 't', branchIds: ['b'], ...over.task });
    const b = mkBranch({
      id: 'b',
      taskId: 't',
      name: 'feat',
      setup: null,
      upstream: 'origin/feat',
      upstreamAhead: 0,
      ahead: 0,
      basePendingFrom: '',
      ...over.branch,
    });
    return buildNeedsYou({
      board: { tasks: [t], branches: [b] },
      sessions: [],
      changeRequests: over.cr
        ? {
            b: {
              number: 7,
              title: '',
              url: '',
              baseRef: 'main',
              state: 'open',
              checksState: '',
              ...over.cr,
            },
          }
        : {},
      approvalTaskIds: new Set(over.approvals ?? []),
      nowMs: NOW_MS,
    }).map((n) => n.kind);
  };

  test('a task with nothing pending waits on nothing', () => {
    expect(waits({})).toEqual([]);
  });

  test('a pull request is CI failed, CI running or awaiting merge by its checks', () => {
    expect(waits({ cr: { checksState: 'FAILURE' } })).toEqual(['CI failed']);
    expect(waits({ cr: { checksState: 'PENDING' } })).toEqual(['CI running']);
    expect(waits({ cr: { checksState: 'SUCCESS' } })).toEqual(['PR awaiting merge']);
    expect(waits({ cr: { checksState: '' } })).toEqual(['PR awaiting merge']);
    expect(waits({ cr: { state: 'draft', checksState: 'SUCCESS' } })).toEqual([]);
    expect(waits({ cr: { state: 'merged' } })).toEqual([]);
  });

  test('waits sort by rank, the task level ones first', () => {
    const kinds = waits({
      task: { needsYou: true, orchestrator: { state: 'down', waiting: 0, restarts: 0 } },
      branch: { upstreamAhead: 2, basePendingFrom: 'old' },
      cr: { checksState: 'FAILURE' },
      approvals: ['t'],
    });
    expect(kinds).toEqual([
      'orchestrator down',
      'approval',
      'review requested',
      'CI failed',
      'rebase pending',
      'push pending',
    ]);
    expect(kinds.map((k) => WAIT_RANK.indexOf(k))).toEqual(
      [...kinds.map((k) => WAIT_RANK.indexOf(k))].sort((x, y) => x - y),
    );
  });

  test('a branch with no upstream pushes when it has commits ahead', () => {
    expect(waits({ branch: { upstream: '', ahead: 1 } })).toEqual(['push pending']);
    expect(waits({ branch: { upstream: '', ahead: 0 } })).toEqual([]);
    expect(waits({ branch: { upstream: 'origin/feat', upstreamAhead: 0, ahead: 3 } })).toEqual([]);
  });
});

describe('rebase-conflict check states', () => {
  const tagFor = (over: Partial<Branch>) => {
    const b = mkBranch({ id: 'b', taskId: 't', setup: null, ...over });
    const graph = buildBranchGraph({
      tasks: [mkTask({ id: 't', branchIds: ['b'] })],
      branches: [b],
      plan: mkPlan(),
      pairs: [],
    });
    const t = branchTag({
      branch: b,
      graph,
      plan: mkPlan(),
      after: new Map(),
      runs: [],
      nowMs: 0,
      hadSession: true,
      mainName: 'main',
    });
    return [t.label, t.actions.map((a) => a.label), t.tip];
  };

  test('done with paths is a conflict with Rebase, done without is clean', () => {
    expect(tagFor({ conflictsIfRebased: ['a.ts', 'b.ts'] })).toEqual([
      'Conflict',
      ['Rebase'],
      'A rebase onto main would conflict in a.ts, b.ts',
    ]);
    expect(tagFor({})[0]).toBe('Clean');
  });

  test('checking and failed never read as clean', () => {
    expect(tagFor({ conflictCheck: 'checking' })[0]).toBe('Checking…');
    expect(
      tagFor({ conflictCheck: 'failed', conflictCheckReason: 'git 2.30 is older than 2.38' }),
    ).toEqual(['Conflict check failed', [], 'git 2.30 is older than 2.38']);
  });
});

// One task with a single script step `release` and one run of it, `run` overriding the defaults.
const releaseTask = (run: Partial<Parameters<typeof mkRun>[0]>) => {
  const script = mkStep({
    id: 'release',
    kind: 'script',
    command: 'make release',
    runsOn: 'each repo',
  });
  const b = mkBranch({ id: 'b', taskId: 't', setup: null });
  const t = mkTask({
    id: 't',
    branchIds: ['b'],
    workflowId: 'w',
    entryStepId: 'release',
    runs: [mkRun({ taskId: 't', stepId: 'release', branchId: 'b', ...run })],
  });
  const p = buildTaskProgress({
    task: t,
    workflow: { id: 'w', name: 'w', steps: [script] },
    branch: () => b,
    repoNick: (id) => id,
  });
  return { t, b, p };
};

describe('script step recovery', () => {
  const actionFor = (state: 'failed' | 'stuck') => {
    const { t, b, p } = releaseTask({ state });
    const status = statusOf(t);
    const blocked = isBlocked(t, p, [b]);
    return taskCell({
      task: t,
      progress: p,
      status,
      blocked,
      branches: [b],
      sessions: [],
    })?.action;
  };

  test('a stuck script run offers Retry like a failed one (R23)', () => {
    expect(actionFor('failed')?.kind).toBe('retry');
    expect(actionFor('stuck')?.kind).toBe('retry');
  });
});
