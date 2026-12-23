// The rules the phone's TypeScript and the desktop's Rust both hold, over one case file. The Rust
// half is `kira-ade-state/tests/twins.rs`.
import { describe, expect, test } from 'bun:test';
import { t } from '@theme/i18n';
import { activityKind, activityLabel } from '../../frontend/src/ade/v2/activity';
import { foldBranchRows, keepShown } from '../../frontend/src/ade/v2/board/branchFold';
import { buildNeedsYou, needsKindLabel, WAIT_RANK } from '../../frontend/src/ade/v2/board/needsYou';
import type { ChangeRequest, Session } from '../../frontend/src/ade/v2/wire';
import { mkBranch, mkTask } from '../unit/support/adeV2Fixtures';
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
