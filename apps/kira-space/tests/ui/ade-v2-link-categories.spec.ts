import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { openDetails, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { linkSnapshots, row, section } from './support/links';

// Link categories and faces: every link lands in its backend category, shows its host, and the slot rows
// are the only main ones. UI half of contract ade-link-categories; backend half: flows/adeflow TestLinkCategories.

const t = (id: string) => `[data-testid="${id}"]`;

interface Face {
  host: string;
  hostKind: string;
  primary: string;
  mono: boolean;
  secondary: string;
}
interface ArtifactFx {
  kind: string;
  title: string;
  ref: string;
  url: string;
  repo: string;
  source: string;
  category: string;
  face: Face;
}

const artifacts = contract<{ artifacts: ArtifactFx[] }>(
  'ade-link-categories',
  'AdeTaskService.Artifacts',
).artifacts;
const taskJira = contract<{ jira: { key: string; url: string; face: Face } }>(
  'ade-link-categories',
  'AdeTaskService.Board#task',
).jira;

const CATEGORIES = [
  'changeRequest',
  'issue',
  'branch',
  'deployment',
  'docs',
  'chat',
  'design',
  'other',
];

async function open(relaunch: Parameters<typeof openPlan>[0]) {
  const { window: page } = await openPlan(
    relaunch,
    linkSnapshots({ jira: taskJira }, artifacts as never),
  );
  await openDetails(page);
  return page;
}

test('contract: each link sits in its backend category', async ({ relaunch }) => {
  const page = await open(relaunch);
  for (const a of artifacts.filter((x) => x.url)) {
    const r = row(section(page, a.category), a.url.replace(/\/$/, ''));
    await expect(r, a.url).toHaveCount(1);
  }
  const present = await page
    .locator(t('ade-links-section'))
    .evaluateAll((els) => els.map((e) => e.getAttribute('data-category')));
  expect(present).toEqual(CATEGORIES.filter((c) => present.includes(c)));
});

test('contract: a row shows its host and primary text from the face', async ({ relaunch }) => {
  const page = await open(relaunch);
  for (const a of artifacts.filter((x) => x.url && x.face.host)) {
    const r = row(page, a.url.replace(/\/$/, ''));
    await expect(r.locator(t('ade-links-row-host')), a.url).toContainText(a.face.host);
    await expect(r.locator(t('ade-links-row-primary')), a.url).toContainText(a.face.primary);
  }
  const slot = row(section(page, 'issue'), taskJira.url);
  await expect(slot.locator(t('ade-links-row-primary'))).toHaveText(taskJira.face.primary);
});

test('contract: the Jira slot is a main link and related categories are muted', async ({
  relaunch,
}) => {
  const page = await open(relaunch);
  await expect(row(section(page, 'issue'), taskJira.url)).toHaveAttribute('data-tier', 'main');
  for (const category of ['chat', 'design', 'other']) {
    const tiers = await section(page, category)
      .locator(t('ade-links-row'))
      .evaluateAll((els) => els.map((e) => e.getAttribute('data-tier')));
    expect(new Set(tiers), category).toEqual(new Set(['related']));
  }
  await expect(page.locator(`${t('ade-links-related')} ${t('ade-links-row-state')}`)).toHaveCount(
    0,
  );
});

// Rows flow through balanced CSS columns (200px minimum): the distinct row lefts count the columns.
const columnsOf = (page: Page, scope = t('ade-links')) =>
  page
    .locator(`${scope} ${t('ade-links-row')}`)
    .evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().left))).size);

const columnsAt = async (relaunch: Parameters<typeof openPlan>[0], width: number) => {
  const { window: page } = await openPlan(
    (options) => relaunch({ ...options, viewport: { width, height: 1000 } }),
    linkSnapshots({ jira: taskJira }, artifacts as never),
  );
  await openDetails(page);
  return columnsOf(page);
};

test('sections flow into more columns as the window widens', async ({ relaunch }) => {
  const narrow = await columnsAt(relaunch, 700);
  const wide = await columnsAt(relaunch, 1500);
  expect(narrow).toBeGreaterThanOrEqual(1);
  expect(wide).toBeGreaterThan(narrow);
  expect(wide).toBeGreaterThanOrEqual(3);
});

test('ten pull requests make two whole boxes and stretch nothing', async ({ relaunch }) => {
  const prs = Array.from({ length: 10 }, (_, i) => ({
    kind: 'changeRequest',
    title: `Pull request ${i + 1}`,
    ref: `api#${100 + i}`,
    url: `https://github.com/acme/api/pull/${100 + i}`,
    status: i % 2 ? 'open' : 'merged',
    repo: 'api',
    source: 'git',
  }));
  const others = artifacts.filter((a) => a.category !== 'changeRequest');
  const { window: page } = await openPlan(
    (options) => relaunch({ ...options, viewport: { width: 1500, height: 1000 } }),
    linkSnapshots({ jira: taskJira }, [...prs, ...others] as never),
  );
  await openDetails(page);
  await expect(section(page, 'changeRequest').locator(t('ade-links-row'))).toHaveCount(10);
  const prBoxes = section(page, 'changeRequest').locator(t('ade-links-box'));
  await expect(prBoxes).toHaveCount(2);
  for (let i = 0; i < 2; i++) {
    await expect(prBoxes.nth(i).locator(t('ade-links-main'))).toHaveCount(1);
    await expect(prBoxes.nth(i).locator(t('ade-links-row'))).toHaveCount(5);
  }
  expect(await columnsOf(page)).toBeGreaterThan(1);

  const boxes = await page.locator(t('ade-links-box')).evaluateAll((els) =>
    els.map((e) => {
      const r = (el: Element | null | undefined) => el?.getBoundingClientRect();
      const box = e.getBoundingClientRect();
      const rows = Array.from(e.querySelectorAll('[data-testid="ade-links-row"]'));
      const head = e.querySelector('[data-testid="ade-links-section-title"]');
      const main = e.querySelector('[data-testid="ade-links-main"]');
      return {
        category: (e.parentElement as HTMLElement).dataset.category,
        rows: rows.length,
        height: box.height,
        content: Array.from(e.children).reduce((h, c) => h + c.getBoundingClientRect().height, 0),
        rowLefts: [...new Set(rows.map((x) => Math.round(r(x)?.left ?? 0) - Math.round(box.left)))],
        rowInColumn: rows.every(
          (x) => (r(x)?.left ?? 0) >= box.left && (r(x)?.right ?? 0) <= box.right,
        ),
        headLeft: Math.round((r(head)?.left ?? 0) - box.left),
        headTop: Math.round((r(head)?.top ?? 0) - box.top),
        headHeight: Math.round(r(head)?.height ?? 0),
        cardLeft: main ? Math.round((r(main)?.left ?? 0) - box.left) : null,
        cardWholeHeight: main ? Math.round(r(main)?.height ?? 0) : null,
        mainRowsHeight: main
          ? Array.from(main.querySelectorAll('[data-testid="ade-links-row"]')).reduce(
              (h, x) => h + (r(x)?.height ?? 0),
              0,
            )
          : null,
      };
    }),
  );
  expect(boxes.length).toBeGreaterThan(2);
  // One left edge: the header and the card border sit on the box edge; every row (card or related) has
  // the same indent; every header has the same height and top; no row leaves its box column.
  expect(new Set(boxes.map((b) => b.headLeft))).toEqual(new Set([0]));
  expect(new Set(boxes.map((b) => b.headTop))).toEqual(new Set([0]));
  expect(new Set(boxes.map((b) => b.headHeight)).size).toBe(1);
  expect(new Set(boxes.flatMap((b) => b.rowLefts)).size).toBe(1);
  expect(new Set(boxes.map((b) => b.cardLeft).filter((x) => x !== null))).toEqual(new Set([0]));
  expect(boxes.every((b) => b.rowInColumn)).toBe(true);
  // A card is whole: it is as tall as its rows plus border and padding, never a clipped fragment.
  for (const b of boxes.filter((x) => x.cardWholeHeight !== null)) {
    expect(b.cardWholeHeight ?? 0, b.category).toBeGreaterThanOrEqual((b.mainRowsHeight ?? 0) + 14);
  }
  // No box is padded to a neighbour's height.
  const tallest = Math.max(
    ...boxes.filter((b) => b.category === 'changeRequest').map((b) => b.height),
  );
  for (const b of boxes.filter((x) => x.rows <= 2)) {
    expect(b.height, b.category).toBeLessThanOrEqual(b.content + 28);
    expect(b.height, b.category).toBeLessThan(tallest);
  }
});

test('the stage dialog caps its links and scrolls them', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    (options) => relaunch({ ...options, viewport: { width: 560, height: 1400 } }),
    linkSnapshots({ jira: taskJira }, artifacts as never),
  );
  await openTask(page, 'T_auth');
  await page.locator(t('ade-step-back')).click();
  const group = page.locator(`${t('ade-stage-links')} [data-capped="true"]`);
  await expect(group).toBeVisible();
  const box = await group.evaluate((e) => ({ h: e.clientHeight, s: e.scrollHeight }));
  expect(box.h).toBeLessThanOrEqual(288);
  expect(box.s).toBeGreaterThan(box.h);
  await expect(page.locator(`${t('ade-stage-links')} ${t('ade-links-title')}`)).toBeVisible();
});
