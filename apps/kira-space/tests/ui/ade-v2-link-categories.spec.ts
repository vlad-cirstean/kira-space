import { expect, style, test, type UiPage } from './fixtures';
import { openPlan, openTask, selectTask, showSide, sideAt } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { token, tokenRgb } from './support/drawn';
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
  await expect(
    page.locator(`${t('ade-links-row')}[data-tier="related"] ${t('ade-links-row-state')}`),
  ).toHaveCount(0);
});

test('a main link tints its glyph, a related one is grey all through, and the glyph says which', async ({
  relaunch,
}) => {
  const page = await open(relaunch);
  const main = row(section(page, 'issue'), taskJira.url).locator(t('ade-links-row-glyph'));
  await expect(main).toHaveAttribute('data-ink', 'accent');
  await expect(main).toContainText('Ticket, main');
  const related = section(page, 'design').locator(t('ade-links-row-glyph')).first();
  await expect(related).toHaveAttribute('data-ink', 'muted');
  await expect(related).toContainText('related');
  const nameInk = (r: ReturnType<typeof row>) =>
    style(r.locator(t('ade-links-row-primary')), 'color');
  expect(await nameInk(section(page, 'design').locator(t('ade-links-row')).first())).toBe(
    tokenRgb('--kira-fg-muted'),
  );
  expect(await nameInk(row(section(page, 'issue'), taskJira.url))).not.toBe(
    tokenRgb('--kira-fg-muted'),
  );
});

test('sections are told apart by a gap, not a heading', async ({ relaunch }) => {
  const page = await open(relaunch);
  const sections = await page.locator(t('ade-links-section')).all();
  const boxes = await Promise.all(sections.map((e) => e.boundingBox()));
  let widest = 0;
  for (let i = 0; i < sections.length; i++) {
    const rows = await sections[i]!.locator(t('ade-links-row')).all();
    const height = (await Promise.all(rows.map((r) => r.boundingBox()))).reduce(
      (sum, b) => sum + (b?.height ?? 0),
      0,
    );
    expect(Math.round(boxes[i]!.height), 'no heading in a section').toBe(Math.round(height));
    if (i > 0) widest = Math.max(widest, boxes[i]!.y - boxes[i - 1]!.y - boxes[i - 1]!.height);
  }
  expect(widest).toBeGreaterThan(2);
});

test('links given in any order still draw grouped', async ({ relaunch }) => {
  const mixed = [...artifacts].reverse();
  const { window: page } = await openPlan(
    relaunch,
    linkSnapshots({ jira: taskJira }, mixed as never),
  );
  await openTask(page, 'T_alerts');
  const present = await Promise.all(
    (await page.locator(t('ade-links-section')).all()).map((e) => e.getAttribute('data-category')),
  );
  expect(present).toEqual(CATEGORIES.filter((c) => present.includes(c)));
  expect(new Set(present).size).toBe(present.length);
});

/** Every row starts at one x and is one line high. */
async function expectOneColumn(page: UiPage, atLeast: number): Promise<void> {
  const rows = page.locator(`${t('ade-links')} ${t('ade-links-row')}`);
  await expect.poll(() => rows.count()).toBeGreaterThanOrEqual(atLeast);
  const boxes = await Promise.all((await rows.all()).map((e) => e.boundingBox()));
  expect(new Set(boxes.map((r) => Math.round(r?.x ?? 0))).size).toBe(1);
  const line = Number.parseFloat(token('--kira-h-sm'));
  for (const box of boxes) expect(Math.round(box?.height ?? 0)).toBeLessThanOrEqual(line);
}

const shown = artifacts.filter((a) => a.url).length;

for (const sideWidth of [320, 480]) {
  test(`at ${sideWidth} the links are one column of one-line rows`, async ({ relaunch }) => {
    const { window: page } = await openPlan(relaunch, [
      ...linkSnapshots({ jira: taskJira }, artifacts as never),
      sideAt(sideWidth),
    ]);
    await openTask(page, 'T_alerts');
    await expectOneColumn(page, shown);
  });
}

test('a side over the body in a narrow window keeps one column', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    (options) => relaunch({ ...options, viewport: { width: 1000, height: 1000 } }),
    linkSnapshots({ jira: taskJira }, artifacts as never),
  );
  await selectTask(page, 'T_alerts');
  await showSide(page, 'main');
  await expectOneColumn(page, shown);
});

test('ten pull requests are ten one-line rows in one section', async ({ relaunch }) => {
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
  await expect(section(page, 'changeRequest')).toHaveCount(1);
  await expectOneColumn(page, 10 + others.filter((a) => a.url).length);
});
