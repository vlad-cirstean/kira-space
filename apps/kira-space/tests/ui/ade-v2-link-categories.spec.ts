import { expect, test, type UiLocator, type UiPage } from './fixtures';
import { openPlan, openTask, selectTask, showSide, sideAt } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { linkSnapshots, row, section } from './support/links';

// Link categories and faces: every link lands in its backend category and shows its host. Backend
// half: adeflow TestLinkCategories.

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
  await openTask(page, 'T_alerts');
  return page;
}

test('contract: each link sits in its backend category', async ({ relaunch }) => {
  const page = await open(relaunch);
  for (const a of artifacts.filter((x) => x.url)) {
    const r = row(section(page, a.category), a.url.replace(/\/$/, ''));
    await expect(r, a.url).toHaveCount(1);
  }
  const present = await Promise.all(
    (await page.locator(t('ade-links-section')).all()).map((e) => e.getAttribute('data-category')),
  );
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
    const tiers = await Promise.all(
      (await section(page, category).locator(t('ade-links-row')).all()).map((e) =>
        e.getAttribute('data-tier'),
      ),
    );
    expect(new Set(tiers), category).toEqual(new Set(['related']));
  }
  await expect(page.locator(`${t('ade-links-related')} ${t('ade-links-row-state')}`)).toHaveCount(
    0,
  );
});

type Box = { x: number; y: number; width: number; height: number };

const boxOf = async (l: UiLocator): Promise<Box | null> =>
  (await l.count()) > 0 ? await l.first().boundingBox() : null;

const boxesOf = async (l: UiLocator) => Promise.all((await l.all()).map((e) => e.boundingBox()));

async function readBoxes(page: UiPage) {
  const sections = await page.locator(t('ade-links-section')).all();
  const found = await Promise.all(
    sections.map(async (s) => {
      const category = (await s.getAttribute('data-category')) ?? undefined;
      const boxes = await s.locator(`:scope > ${t('ade-links-box')}`).all();
      return Promise.all(boxes.map((e) => readBox(e, category)));
    }),
  );
  return found.flat();
}

async function readBox(e: UiLocator, category: string | undefined) {
  const box = (await e.boundingBox()) ?? { x: 0, y: 0, width: 0, height: 0 };
  const rows = await boxesOf(e.locator(t('ade-links-row')));
  const head = await boxOf(e.locator(t('ade-links-section-title')));
  const main = e.locator(t('ade-links-main'));
  const mainBox = await boxOf(main);
  const mainRows = await boxesOf(main.first().locator(t('ade-links-row')));
  const children = await boxesOf(e.locator(':scope > *'));
  const right = box.x + box.width;
  return {
    category,
    rows: rows.length,
    height: box.height,
    content: children.reduce((h, c) => h + (c?.height ?? 0), 0),
    // Round the offset, not each edge: a column starting on a fraction of a pixel is not an indent.
    rowLefts: [...new Set(rows.map((r) => Math.round((r?.x ?? 0) - box.x)))],
    rowInColumn: rows.every((r) => (r?.x ?? 0) >= box.x && (r ? r.x + r.width : 0) <= right),
    headLeft: Math.round((head?.x ?? 0) - box.x),
    headTop: Math.round((head?.y ?? 0) - box.y),
    headHeight: Math.round(head?.height ?? 0),
    cardLeft: mainBox ? Math.round(mainBox.x - box.x) : null,
    cardWholeHeight: mainBox ? Math.round(mainBox.height) : null,
    mainRowsHeight: mainBox ? mainRows.reduce((h, r) => h + (r?.height ?? 0), 0) : null,
  };
}

const columnsOf = async (page: UiPage, scope = t('ade-links')) => {
  const rows = await page.locator(`${scope} ${t('ade-links-row')}`).all();
  const boxes = await Promise.all(rows.map((e) => e.boundingBox()));
  return new Set(boxes.map((r) => Math.round(r?.x ?? 0))).size;
};

const columnsAt = async (relaunch: Parameters<typeof openPlan>[0], sideWidth: number) => {
  const { window: page } = await openPlan(relaunch, [
    ...linkSnapshots({ jira: taskJira }, artifacts as never),
    sideAt(sideWidth),
  ]);
  await openTask(page, 'T_alerts');
  return columnsOf(page);
};

test('sections flow into more columns as the side widens', async ({ relaunch }) => {
  expect(await columnsAt(relaunch, 320)).toBe(1);
  expect(await columnsAt(relaunch, 480)).toBeGreaterThan(1);
});

test('a side over the body in a narrow window flows into columns', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    (options) => relaunch({ ...options, viewport: { width: 1000, height: 1000 } }),
    linkSnapshots({ jira: taskJira }, artifacts as never),
  );
  await selectTask(page, 'T_alerts');
  await showSide(page, 'main');
  await expect.poll(() => columnsOf(page)).toBeGreaterThan(1);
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
    // Whole rows: the wire's decoder refuses one with fields left out.
    sessionId: '',
    createdAt: 1_000,
  }));
  const others = artifacts.filter((a) => a.category !== 'changeRequest');
  const { window: page } = await openPlan(relaunch, [
    ...linkSnapshots({ jira: taskJira }, [...prs, ...others] as never),
    sideAt(480),
  ]);
  await openTask(page, 'T_alerts');
  await expect(section(page, 'changeRequest').locator(t('ade-links-row'))).toHaveCount(10);
  const prBoxes = section(page, 'changeRequest').locator(t('ade-links-box'));
  await expect(prBoxes).toHaveCount(2);
  for (let i = 0; i < 2; i++) {
    await expect(prBoxes.nth(i).locator(t('ade-links-main'))).toHaveCount(1);
    await expect(prBoxes.nth(i).locator(t('ade-links-row'))).toHaveCount(5);
  }
  expect(await columnsOf(page)).toBeGreaterThan(1);

  const boxes = await readBoxes(page);
  expect(boxes.length).toBeGreaterThan(2);
  // One left edge: header and card border on the box edge, equal row indent, equal header height.
  expect(new Set(boxes.map((b) => b.headLeft))).toEqual(new Set([0]));
  expect(new Set(boxes.map((b) => b.headTop))).toEqual(new Set([0]));
  expect(new Set(boxes.map((b) => b.headHeight)).size).toBe(1);
  expect(new Set(boxes.flatMap((b) => b.rowLefts)).size).toBe(1);
  expect(new Set(boxes.map((b) => b.cardLeft).filter((x) => x !== null))).toEqual(new Set([0]));
  expect(boxes.every((b) => b.rowInColumn)).toBe(true);
  for (const b of boxes.filter((x) => x.cardWholeHeight !== null)) {
    expect(b.cardWholeHeight ?? 0, b.category).toBeGreaterThanOrEqual((b.mainRowsHeight ?? 0) + 14);
  }
  const tallest = Math.max(
    ...boxes.filter((b) => b.category === 'changeRequest').map((b) => b.height),
  );
  for (const b of boxes.filter((x) => x.rows <= 2)) {
    expect(b.height, b.category).toBeLessThanOrEqual(b.content + 28);
    expect(b.height, b.category).toBeLessThan(tallest);
  }
});
