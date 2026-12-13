import type { Page } from '@playwright/test';
import { parseStepsText, renderedSteps } from '../support/stepsText';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute } from './support/taskRoute';

// Contract ade-timeline; backend half: flows/adeflow TestTaskTimeline. The phone shows the same
// rail as the desktop, vertical, on top; the events follow the notes and share the Details
// Timeline toggle state.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

// The open state persists per device, so click only when closed.
async function openTimeline(page: Page): Promise<void> {
  const toggle = page.locator(t('task-timeline-toggle'));
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
}

test.beforeEach(async ({ server, app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
  server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
  await app();
});

test('contract: the task screen lists the steps in order, below the header, events after notes', async ({
  page,
  server,
}) => {
  await openTaskByRoute(page, server.url, FIX);
  const { lines } = parseStepsText(
    contract<{ stepsText: string }>('ade-timeline', 'TaskTimeline').stepsText,
  );
  const items = page.locator(`${t('ade-task-steps')} ${t('ade-step-rail-item')}`);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  const rail = await page.locator(t('ade-task-steps')).boundingBox();
  const head = await page.locator(t('task-head')).boundingBox();
  expect(rail && head && rail.y > head.y).toBe(true);
  const events = await page.locator(t('task-timeline')).boundingBox();
  const notes = await page.locator(t('task-notes')).boundingBox();
  expect(events && notes && events.y > notes.y).toBe(true);
});

test('contract: the task screen nests substeps and shows the total', async ({ page, server }) => {
  const sub = contract<{ stepsText: string }>('ade-timeline', 'Substeps#timeline');
  server.state.replies.timeline = sub;
  await openTaskByRoute(page, server.url, FIX);
  const { lines, total } = parseStepsText(sub.stepsText);
  const items = page.locator(`${t('ade-task-steps')} ${t('ade-step-rail-item')}`);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  await expect(page.locator(t('ade-step-rail-total'))).toHaveText(`Substeps ${total}`);
  const tile = page.locator(`${t('ade-step-rail-item')}[data-depth="1"]`).first();
  const owner = page
    .locator(`${t('ade-step-rail-item')}[data-depth="0"]`)
    .filter({ has: page.locator(t('ade-step-rail-sub')) })
    .first()
    .locator(t('ade-step-rail-name'))
    .first();
  const subBox = await tile.boundingBox();
  const nameBox = await owner.boundingBox();
  expect(subBox && nameBox && subBox.y > nameBox.y).toBe(true);
});

test('contract: an off route event shows its badge text and no reason', async ({
  page,
  server,
}) => {
  await openTaskByRoute(page, server.url, FIX);
  await openTimeline(page);
  const off = page.locator(`${t('task-timeline-event')}[data-off-route="true"]`);
  await expect(off).toHaveCount(1);
  await expect(off).toContainText('Off route');
  await expect(off).toContainText('No reason given');
});

test('the timeline is closed until opened, the rail stays visible', async ({ page, server }) => {
  await openTaskByRoute(page, server.url, FIX);
  const toggle = page.locator(t('task-timeline-toggle'));
  const count = contract<{ events: unknown[] }>('ade-timeline', 'TaskTimeline').events.length;
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator(t('task-timeline-event'))).toHaveCount(0);
  await expect(toggle).toContainText(String(count));
  await expect(page.locator(t('ade-step-rail'))).toBeVisible();
  await toggle.click();
  await expect(page.locator(t('task-timeline-event'))).toHaveCount(count);
  await expect(page.locator(t('ade-step-rail'))).toBeVisible();
});

test('contract: badges and decision lines on the phone', async ({ page, server }) => {
  const div = contract<{ events: { kind: string }[] }>('ade-timeline', 'Divergence#timeline');
  server.state.replies.timeline = div;
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${t('ade-step-rail-item')}[data-off-playbook="true"]`)).toHaveCount(2);
  await expect(page.locator(t('ade-step-rail-off-playbook')).first()).toHaveText('Off playbook');
  // The phone shows the reason as a muted line, not a tooltip badge.
  await expect(page.locator(t('ade-step-rail-divergence'))).toBeHidden();
  const line = page.locator(t('ade-step-rail-divergence-line'));
  await expect(line).toContainText('Divergence accepted');
  await expect(line).toContainText('the user asked for it');
  await openTimeline(page);
  const events = page.locator(t('task-timeline-event'));
  await expect(events).toHaveCount(div.events.length);
  await expect(events.filter({ hasText: 'Extra accepted as a divergence' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Ship sent back' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Ship accepted' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Finish forwarded to orchestrator' })).toHaveCount(1);
});
