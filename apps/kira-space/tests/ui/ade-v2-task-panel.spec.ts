import { expect, settle, style, test } from './fixtures';
import {
  adeBoard,
  adeFixture,
  archivedTaskFx,
  BAND_RGB,
  bandOfTask,
  FIXED_NOW,
  openArchivedActivity,
  openPlan,
  openTask,
  sideAt,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { token } from './support/drawn';
import { IPC } from './support/ipcChannels';
import { openCard, section } from './support/links';
import type { ControlSnapshot } from './support/types';

// Contract ade-task-panel; backend half: flows/adeflow TestTaskPanelOrigins.

interface HandoverFx {
  id: string;
  taskId: string;
  sessionId: string;
  createdAt: number;
  updatedAt: number;
}
interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  url: string;
  source: string;
  sessionId: string;
  createdAt: number;
}

const SESSION = {
  '00000000-0000-4000-8000-000000000001': 'sp22',
  '00000000-0000-4000-8000-000000000002': 't2',
} as const;
const sessionOf = (id: string): string => SESSION[id as keyof typeof SESSION] ?? '';

function handovers(): HandoverFx[] {
  const res = contract<{ handovers: HandoverFx[] }>('ade-task-panel', 'AdeTaskService.Handovers');
  return res.handovers.map((h, i) => ({
    ...h,
    id: `h_${i}`,
    taskId: 'T_alerts',
    sessionId: sessionOf(h.sessionId),
    createdAt: FIXED_NOW - 5000 + i,
    updatedAt: FIXED_NOW - 5000 + i,
  }));
}

function artifacts(): { artifacts: ArtifactFx[]; gaps: never[] } {
  const res = contract<{ artifacts: ArtifactFx[] }>('ade-task-panel', 'AdeTaskService.Artifacts');
  return {
    gaps: [],
    artifacts: res.artifacts.map((a, i) => ({
      ...a,
      id: a.source === 'agent' || a.source === 'user' ? `a_${i}` : '',
      sessionId: sessionOf(a.sessionId),
      createdAt: FIXED_NOW - 4000 + i,
    })),
  };
}

function sessions(): { sessions: Record<string, unknown>[] } {
  const all = adeFixture<{ sessions: Record<string, unknown>[] }>('sessions').sessions;
  const base = all.find((s) => s.id === 'sp22');
  if (!base) throw new Error('fixture session sp22 missing');
  return { sessions: [...all, { ...base, id: 't2', state: 'stopped' }] };
}

const panel = (): ControlSnapshot[] => [
  { channel: IPC.adeTaskHandovers, response: { handovers: handovers() } },
  { channel: IPC.adeTaskArtifacts, response: artifacts() },
  { channel: IPC.adeTaskSessions, response: sessions() },
];

async function openActivity(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<void> {
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
}

async function expectBandUnderTitle(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<string> {
  const band = page.locator(`${t('ade-panel-head')} ${t('ade-task-band')}`);
  const [bandBox, titleBox, tabBox] = await Promise.all([
    band.boundingBox(),
    page.locator(t('ade-panel-title')).boundingBox(),
    page.locator('[data-testid^="ade-panel-tab-"]').first().boundingBox(),
  ]);
  expect(titleBox?.y ?? 0).toBeGreaterThanOrEqual(bandBox?.y ?? 0);
  expect((titleBox?.y ?? 0) + (titleBox?.height ?? 0)).toBeLessThanOrEqual(
    (bandBox?.y ?? 0) + (bandBox?.height ?? 0) + 1,
  );
  expect(tabBox?.y ?? 0).toBeGreaterThanOrEqual((bandBox?.y ?? 0) + (bandBox?.height ?? 0));
  await expect(page.locator(`${t('ade-panel-head')} ${t('ade-task-line')}`)).toHaveCount(0);
  const bg = await style(band, 'background-color');
  expect(BAND_RGB).toContain(bg);
  return bg;
}

test('sessions sit beside a side panel of Details and Activity, and Files is an icon', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, panel());
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(t('ade-panel-tab-main'))).toHaveText(/Details/);
  await expect(page.locator(t('ade-panel-tab-activity'))).toBeVisible();
  await expect(page.locator('[data-testid^="ade-panel-tab-"]')).toHaveCount(2);
  await expect(page.locator(t('ade-panel-tab-files'))).toHaveCount(0);
  await expect(page.locator(t('ade-panel-title'))).toBeVisible();
  const [sessions, side] = await Promise.all([
    page.locator(t('ade-sessions-tab')).boundingBox(),
    page.locator(t('ade-task-side')).boundingBox(),
  ]);
  expect((side?.x ?? 0) + 1).toBeGreaterThanOrEqual((sessions?.x ?? 0) + (sessions?.width ?? 0));
  expect(await expectBandUnderTitle(page)).toBe(bandOfTask('T_alerts').rest);
});

test('Files is a header icon: no tab, no right-click or More entry', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, panel());
  await openTask(page, 'T_cart');
  await expect(page.locator(t('ade-panel-files'))).toBeVisible();
  const files = page.locator('[data-testid^="menu-item-"][data-testid*="files"]');
  await page.locator(t('ade-panel-title')).click({ button: 'right' });
  await expect(page.locator('[data-testid^="menu-item-"]').first()).toBeVisible();
  await expect(files).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.locator(t('ade-panel-more')).click();
  await expect(page.locator('[data-testid^="menu-item-"]').first()).toBeVisible();
  await expect(files).toHaveCount(0);
});

test('Main shows branches with their PR line and never handover text', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, panel());
  await openTask(page, 'T_bill');
  await expect(page.locator(t('ade-task-branch-pr'))).toHaveCount(2);
  await expect(page.locator(t('ade-task-branch-pr-base')).first()).toHaveText('→ main');
  const failed = page.locator(`${t('ade-task-branch-pr-state')}[data-checks="failure"]`);
  await expect(failed).toHaveCount(1);
  await expect(page.locator(`${t('ade-task-branch')}[data-branch-id="b_billdash"]`)).toBeVisible();
  await expect(page.locator(`${t('ade-task-branch-pr')}[data-branch-id="b_billdash"]`)).toHaveCount(
    0,
  );
  await expect(page.locator(t('ade-task-chain'))).toHaveCount(0);
});

test('Main groups links under Tickets, Pull requests and Other', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, panel());
  await openTask(page, 'T_alerts');
  await expect(
    section(page, 'issue').locator(t('ade-links-row'), { hasText: 'PAY-130' }),
  ).toHaveCount(1);
  await expect(
    section(page, 'changeRequest').locator(t('ade-links-row'), { hasText: 'Fix login' }),
  ).toHaveCount(1);
  await expect(
    section(page, 'other').locator(t('ade-links-row'), { hasText: 'Runbook' }),
  ).toHaveCount(1);
  const labels = page.locator(t('ade-links-row-primary'));
  const count = await labels.count();
  for (let i = 0; i < count; i++) {
    expect((await labels.nth(i).textContent())?.trim()).not.toMatch(/^[#!]?\d+$/);
  }
  const card = await openCard(page, 'Runbook');
  expect(await card.locator(t('ade-links-card-title')).getAttribute('href')).toBeTruthy();
});

test('session links pick that session in the strip', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, panel());
  await openActivity(page);
  await page.locator(t('ade-handover-draft')).locator(t('ade-origin-session')).click();
  await expect(page.locator(t('ade-session-tab-sp22'))).toHaveAttribute('data-selected', 'true');

  await page.locator(t('ade-panel-tab-main')).click();
  const runbook = await openCard(page, 'Runbook');
  await runbook.locator(t('ade-origin-session')).click();
  await expect(page.locator(t('ade-session-tab-sp22'))).toHaveAttribute('data-selected', 'true');
  await settle(page, 'a card must not stay open after its session link');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  const other = await openCard(page, 'Other docs');
  await expect(other.locator(t('ade-origin-session'))).toHaveCount(0);
});

test('an archived task opens Activity read-only', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    ...panel(),
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx() },
  ]);
  await openArchivedActivity(page);
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
  await expect(page.locator(t('ade-links-add'))).toHaveCount(0);
  const card = await openCard(page, 'Runbook');
  await expect(card.locator(t('ade-links-card-edit'))).toHaveCount(0);
  await expect(card.locator(t('ade-links-card-remove'))).toHaveCount(0);
});

// Layout only, no IPC: the backend half has nothing to assert.
for (const sideWidth of [300, 480]) {
  test(`Details rows share one grid at side width ${sideWidth}`, async ({ relaunch }) => {
    const withParent = adeBoard((b) => {
      Object.assign(b.tasks.find((x) => x.id === 'T_bill') ?? {}, { parentId: 'T_alerts' });
    });
    const { window: page } = await openPlan(relaunch, [
      ...panel(),
      { channel: IPC.adeTaskBoard, response: withParent },
      sideAt(sideWidth),
    ]);
    await page.setViewportSize({ width: 2200, height: 960 });
    await openTask(page, 'T_bill');
    await expect(page.locator(t('ade-main-tab'))).toBeVisible();
    const fields = page.locator(`${t('ade-main-fields')} [data-slot="field"]`);
    expect(await fields.count()).toBeGreaterThanOrEqual(3);
    const boxes = await Promise.all(
      (await fields.all()).map(async (el) => {
        const label = el.locator(':scope > [data-slot="field-label"]');
        const control = el.locator(':scope > :not([data-slot="field-label"])').first();
        const lb = (await label.count()) > 0 ? await label.boundingBox() : null;
        const cb = (await control.count()) > 0 ? await control.boundingBox() : null;
        return {
          labelX: lb?.x ?? null,
          controlX: cb?.x ?? null,
          labelY: lb?.y ?? 0,
          controlY: cb?.y ?? 99,
        };
      }),
    );
    const uniq = (xs: (number | null)[]) => [...new Set(xs.map((v) => Math.round(v ?? -1)))];
    expect(uniq(boxes.map((b) => b.labelX))).toHaveLength(1);
    expect(uniq(boxes.map((b) => b.controlX))).toHaveLength(1);
    for (const b of boxes) {
      expect(b.labelX ?? 99).toBeLessThan(b.controlX ?? 0);
      expect(Math.abs(b.labelY - b.controlY)).toBeLessThan(8);
    }
    const rows = await Promise.all(
      (await page.locator(`${t('ade-main-tab')} [data-slot="ade-row"]`).all()).map(async (el) => {
        const lead = el.locator(':scope > [data-slot="ade-row-lead"]');
        return {
          depth: Number(await el.getAttribute('data-depth')),
          lead: (await lead.count()) > 0 ? ((await lead.boundingBox())?.x ?? null) : null,
          height: (await el.boundingBox())?.height ?? 0,
        };
      }),
    );
    const leadAt = (d: number) => uniq(rows.filter((r) => r.depth === d).map((r) => r.lead));
    const depths = [...new Set(rows.map((r) => r.depth))].sort();
    for (const d of depths) expect(leadAt(d)).toHaveLength(1);
    for (const d of depths.slice(1)) {
      expect((leadAt(d)[0] ?? 0) - (leadAt(d - 1)[0] ?? 0)).toBe(12);
    }
    // The shallowest branches waste no indent: their mark starts where the row does.
    const first = await page
      .locator(`${t('ade-main-tab')} ${t('ade-task-branch')}`)
      .first()
      .boundingBox();
    expect(leadAt(depths[0] ?? 0)).toEqual([Math.round(first?.x ?? -1)]);
  });
}

test('a Details branch keeps to its lines and never wraps', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [...panel(), sideAt(300)]);
  await page.setViewportSize({ width: 2200, height: 960 });
  await openTask(page, 'T_bill');
  const branches = page.locator(`${t('ade-main-tab')} ${t('ade-task-branch')}`);
  const requests = page.locator(`${t('ade-main-tab')} ${t('ade-task-branch-pr')}`);
  await expect(branches.first()).toBeVisible();
  await expect(requests.first()).toBeVisible();
  // Facts with actions, name, landed marks: at most four control lines.
  const line = Number.parseFloat(token('--kira-h-sm'));
  for (const branch of await branches.all()) {
    expect((await branch.boundingBox())?.height ?? Number.NaN).toBeLessThanOrEqual(4 * line);
  }
  for (const request of await requests.all()) {
    expect((await request.boundingBox())?.height ?? Number.NaN).toBeLessThanOrEqual(line);
  }
});
