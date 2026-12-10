import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { phoneBands } from '../../frontend/mobile/state/phonePlan';
import { buildTimeline } from '../../frontend/src/ade/v2/board/timeline';
import type { Board } from '../../frontend/src/ade/v2/wire';
import {
  DEFAULT_STATUS_DEFAULTS,
  DEFAULT_STATUSES,
  mkBranch,
  mkPlan,
  mkTask,
} from './support/adeV2Fixtures';

// 2026-09-22 is a Tuesday; the flow test writes the board and settings the phone reads.
const TODAY = '2026-09-22';
const contract = JSON.parse(
  readFileSync(join(import.meta.dir, '../contract/mobile-plan.json'), 'utf8'),
) as Record<string, never>;

function timeline(board: Board, settings: Parameters<typeof buildTimeline>[0]['settings']) {
  return buildTimeline({
    board,
    settings,
    today: TODAY,
    localDayOf: (ms) => new Date(ms).toISOString().slice(0, 10),
    repoLabel: (id) => id,
    history: [],
    showAllItems: true,
    showHistory: false,
  });
}

describe('phone plan bands', () => {
  test('the contract board keeps merge order, drops shelves and hides empty days', () => {
    const board = contract['http:GET /api/ade/board#plan-order'] as Board;
    const settings = contract['http:GET /api/ade/plan-settings'] as never;
    const title = (id: string) => board.tasks.find((t) => t.id === id)?.title;
    const view = timeline(board, settings);
    const bands = phoneBands(view, 6);
    const sprint = board.tasks.find((t) => t.title === 'Plan the sprint')?.id ?? '';
    expect(view.entries.get(sprint)?.days).toEqual([1, 3]);
    // The 2h task merges before the 2d task planned first; Thu 24 is off and empty.
    expect(bands.map((b) => [b.label, b.taskIds.map(title)])).toEqual([
      ['Fri 18', ['Old bug']],
      ['Today', ['Fix cart', 'Ship login']],
      ['Wed 23', ['Write docs', 'Plan the sprint']],
      ['Further out', ['Spike']],
    ]);
    expect(bands[0]?.overdueCount).toBe(1);
    expect(bands[2]?.overHours).toBe(1);
  });

  test('an unplaced review item lands right above the task that builds on it', () => {
    const iso = (k: number) => new Date(Date.UTC(2026, 8, 22 + k)).toISOString().slice(0, 10);
    const ids = ['a', 'b', 'rev'];
    const tasks = ids.map((id) =>
      mkTask({ id, kind: id === 'rev' ? 'review' : 'task', est: '1h', branchIds: [`b_${id}`] }),
    );
    const branches = ids.map((id) =>
      mkBranch({ id: `b_${id}`, taskId: id, kind: id === 'rev' ? 'review' : 'mine' }),
    );
    const stacked = branches.find((x) => x.id === 'b_b');
    if (stacked) stacked.baseBranchId = 'b_rev';
    const board: Board = {
      tasks,
      branches,
      plan: mkPlan({ day: { a: iso(0), b: iso(1) }, order: ids }),
      pairs: [],
      statuses: DEFAULT_STATUSES,
      statusDefaults: DEFAULT_STATUS_DEFAULTS,
      repos: [],
      worktreeBasePath: '',
      autofetchMinutes: 0,
    };
    const settings = {
      historyDays: 14,
      offDays: [],
      workWeekendDays: [],
      workdayHours: 6,
      spanDayShare: 0.5,
    };
    const bands = phoneBands(timeline(board, settings), 6);
    expect(bands.map((b) => [b.label, b.taskIds])).toEqual([
      ['Today', ['a']],
      ['Wed 23', ['rev', 'b']],
    ]);
  });
});
