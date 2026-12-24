// The rules the phone's TypeScript and the desktop's Rust both hold, over one case file. The Rust
// half is `kira-ade-state/tests/twins.rs`.
import { describe, expect, test } from 'bun:test';
import { t } from '@theme/i18n';
import { activityKind, activityLabel, withTuiActivity } from '../../frontend/src/ade/v2/activity';
import { branchTag } from '../../frontend/src/ade/v2/board/actions';
import { foldBranchRows, keepShown } from '../../frontend/src/ade/v2/board/branchFold';
import { buildBranchGraph } from '../../frontend/src/ade/v2/board/branchGraph';
import { buildNeedsYou, needsKindLabel, WAIT_RANK } from '../../frontend/src/ade/v2/board/needsYou';
import { shelfIds, withShelved } from '../../frontend/src/ade/v2/board/shelf';
import { lastSaidOf, taskSessionsOf } from '../../frontend/src/ade/v2/board/taskSessions';
import type { ChangeRequest, Session } from '../../frontend/src/ade/v2/wire';
import { mkBranch, mkPlan, mkTask } from '../unit/support/adeV2Fixtures';
import cases from './cases.json';

const session = (over: object): Session =>
  ({
    id: '',
    mode: '',
    state: '',
    activity: '',
    taskId: '',
    branchId: '',
    lastActiveAt: 0,
    unseen: false,
    ...over,
  }) as unknown as Session;

test('session state', () => {
  for (const c of cases.activity) expect(activityKind(session(c.session))).toBe(c.kind as never);
});

test('labels', () => {
  expect(Object.keys(cases.waitKinds)).toEqual([...WAIT_RANK]);
  for (const [kind, key] of Object.entries(cases.waitKinds))
    expect(needsKindLabel(kind as never)).toBe(t(key as never));
  for (const [kind, key] of Object.entries(cases.activityKinds))
    expect(activityLabel(kind as never)).toBe(t(key as never));
});

describe('branch fold', () => {
  for (const c of cases.fold) {
    test(c.name, () => {
      const { shown, hidden } = foldBranchRows(c.rows, c.cap);
      expect([...shown].sort()).toEqual(c.shown);
      expect(hidden).toBe(c.hidden);
    });
  }
  test('rows that stay', () => {
    for (const c of cases.keepShown) {
      const branch = { ...mkBranch({ id: 'x', taskId: 't' }), ...c.branch } as never;
      expect(keepShown(branch, c.hasPr, c.sessionLive)).toBe(c.keep);
    }
  });
});

describe('needs you', () => {
  for (const c of cases.needsYou) {
    test(c.name, () => {
      const items = buildNeedsYou({
        board: {
          tasks: c.tasks.map((task) => mkTask(task as never)),
          branches: c.branches.map((b) => mkBranch(b as never)),
          unattached: c.unattached,
        },
        sessions: c.sessions.map(session),
        changeRequests: c.changeRequests as unknown as Record<string, ChangeRequest>,
        approvalTaskIds: new Set(c.approvalTaskIds),
        nowMs: c.nowMs,
      });
      expect(
        items.map(({ id, action, branchId, sessionId, ageMs }) => ({
          id,
          action,
          branchId,
          sessionId,
          ageMs,
        })),
      ).toEqual(c.expect as never);
    });
  }
});

describe('branch tags', () => {
  for (const c of cases.branchTags) {
    test(c.name, () => {
      const branch = { ...mkBranch({ id: 'x', taskId: 't' }), ...c.branch } as never;
      const task = mkTask({ id: 't', branchIds: ['x'] });
      const tag = branchTag({
        branch,
        graph: buildBranchGraph({ tasks: [task], branches: [branch], plan: mkPlan({}), pairs: [] }),
        plan: { unpushed: (c.unpushed ? { x: true } : {}) as Record<string, boolean> },
        after: new Map(),
        nowMs: 0,
        hadSession: false,
        mainName: 'main',
      });
      expect([tag.kind, tag.tone]).toEqual([c.kind, c.tone] as never);
    });
  }
});

describe('task sessions', () => {
  for (const c of cases.taskSessions) {
    test(c.name, () => {
      const sessions = c.sessions.map(session);
      expect(taskSessionsOf(sessions)).toEqual({ state: c.state, count: c.count } as never);
      expect(lastSaidOf(sessions)?.id ?? null).toBe(c.lastSaid);
    });
  }
});

describe('shelves', () => {
  const [first] = cases.shelves;
  const board = {
    tasks: (first?.tasks ?? []).map((id) => mkTask({ id })),
    plan: mkPlan(first?.plan as never),
  };
  test('which shelf holds which task', () => {
    for (const shelf of ['plan', 'later', 'backlog'] as const)
      expect(shelfIds(board, shelf)).toEqual(first?.shelves[shelf] as never);
  });
  for (const c of cases.shelve) {
    test(c.name, () => {
      const { plan } = withShelved(board, c as never);
      expect([plan.order, plan.day, plan.backlog]).toEqual([c.order, c.day, c.backlog] as never);
    });
  }
});

describe('terminal activity', () => {
  for (const c of cases.tuiActivity) {
    test(c.name, () => {
      const hooks = new Map(c.hook ? [[c.session.terminalId, c.hook as never]] : []);
      const [out] = withTuiActivity([session(c.session)], hooks);
      expect([out?.activity, out?.lastActiveAt]).toEqual([c.activity, c.lastActiveAt] as never);
    });
  }
});
