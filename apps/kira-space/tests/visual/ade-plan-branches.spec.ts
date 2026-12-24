import { look, test } from '../ui/fixtures';
import { adeBoard, openPlan, revealRow } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';

// Branch chips on the Plan board.

const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const row = (id: string) => `[data-testid="ade-branch-row"][data-branch-id="${id}"]`;

test('plan branch chips', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const auth = b.branches.find((x) => x.id === 'b_auth');
    if (!auth) throw new Error('fixture branch missing');
    auth.basePendingFrom = 'develop';
  });
  const { window } = await openPlan(relaunch, [{ channel: IPC.adeTaskBoard, response: board }]);
  await window.setViewportSize({ width: 1400, height: 1800 });
  await look(window.locator(card('T_search')), 'plan-branches-stacked.png');
  // Review tasks plan like tasks now, so R_li falls past the first page.
  await window.locator('[data-testid="ade-load-all"]').click();
  await look(window.locator(card('R_li')), 'plan-branches-review.png');
  await look(window.locator(row('b_auth')), 'plan-branches-pending.png');
  // The tip opens from the name or line 2, not the bare row.
  await window.locator(`${row('b_auth')} [data-testid="ade-branch-name"]`).hover();
  await look(window.locator('[data-testid="ade-branch-tip"]'), 'plan-branch-tip.png');
  await revealRow(window, 'b_deps', 'board', 'ade-branch-review');
  await window.locator(`${row('b_deps')} [data-testid="ade-branch-review"]`).hover();
  await look(
    window.locator('[data-slot="tooltip-content"][data-variant="default"]'),
    'plan-branch-plain-tip.png',
  );
});
