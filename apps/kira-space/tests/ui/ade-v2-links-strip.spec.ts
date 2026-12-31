import { expect, test } from './fixtures';
import { adeFixture, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { faced, openCard, openIn, row, section } from './support/links';
import type { ControlSnapshot } from './support/types';

// The link strip: category sections, the click-open card, keyboard, loading, and the strip in the
// handoff and Run dialogs.

interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  ref: string;
  url: string;
  status: string;
  repo: string;
  source: string;
  sessionId: string;
  createdAt: number;
}

const listed = (): ArtifactFx[] =>
  contract<{ artifacts: ArtifactFx[] }>(
    'ade-details-links',
    'AdeTaskService.Artifacts',
  ).artifacts.map((a, i) => ({ ...a, id: a.source === 'user' ? `a_${i}` : '' }));

const DETECTED_BRANCH: ArtifactFx = {
  id: '',
  kind: 'branch',
  title: 'feat/api-work',
  ref: 'feat/api-work',
  url: 'https://forge.test/acme/api/-/tree/feat/api-work',
  status: 'pushed',
  repo: 'api',
  source: 'git',
  sessionId: '',
  createdAt: 0,
};

const DEPLOYMENT: ArtifactFx = {
  ...DETECTED_BRANCH,
  kind: 'deployment',
  title: 'staging',
  ref: 'abc1234',
  url: '',
  status: 'deployed',
};

const DETECTED_CR: ArtifactFx = {
  ...DETECTED_BRANCH,
  kind: 'changeRequest',
  title: 'api!7',
  ref: 'api!7',
  url: 'https://forge.test/acme/api/-/merge_requests/7',
  status: 'open',
};

const base = (artifacts: ArtifactFx[] = [...listed(), DETECTED_CR]): ControlSnapshot[] => [
  { channel: IPC.adeTaskArtifacts, response: { artifacts: artifacts.map(faced), gaps: [] } },
  {
    channel: IPC.adeTaskAddLink,
    response: contract('ade-details-links', 'AdeTaskService.AddLink'),
  },
  { channel: IPC.adeTaskRemoveArtifact, response: null },
  { channel: IPC.linkOpenExternal, response: null },
];

const OWN_PR_URL = 'https://github.com/acme/api/pull/77';
const OWN_PR: ArtifactFx = {
  ...DETECTED_BRANCH,
  id: 'a_own',
  kind: 'changeRequest',
  title: 'Own PR',
  ref: '#77',
  url: OWN_PR_URL,
  status: '',
  source: 'agent',
  createdAt: 5,
};

function ownPrControl(): ControlSnapshot[] {
  const response = adeFixture<{ branches: Record<string, unknown> }>('change-requests');
  response.branches.d_alerts_api = {
    ...(response.branches.b_cart as object),
    number: 77,
    title: 'Own PR',
    state: 'Open',
    url: OWN_PR_URL,
  };
  return [{ channel: IPC.adeTaskChangeRequests, response }, ...base([...listed(), OWN_PR])];
}

test('eight links stack in category sections; only the task own links are main tier', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const strip = page.locator(t('ade-links'));
  await expect(
    Promise.all(
      (await strip.locator(t('ade-links-section')).all()).map((e) =>
        e.getAttribute('data-category'),
      ),
    ),
  ).resolves.toEqual(['changeRequest', 'issue', 'branch', 'docs', 'other']);
  await expect(strip.locator(t('ade-links-row'))).toHaveCount(8);
  await expect(strip.locator(`${t('ade-links-row')}[data-tier="main"]`)).toHaveCount(2);
  const tier = (category: string, name: 'main' | 'related') =>
    section(page, category).locator(`${t('ade-links-row')}[data-tier="${name}"]`);
  await expect(tier('changeRequest', 'main')).toHaveCount(1);
  await expect(tier('issue', 'main')).toHaveCount(1);
  await expect(tier('docs', 'main')).toHaveCount(0);
  await expect(tier('docs', 'related')).toHaveCount(
    await section(page, 'docs').locator(t('ade-links-row')).count(),
  );
  const panel = await page.locator(t('ade-main-tab')).boundingBox();
  expect(panel?.width ?? 0).toBeGreaterThanOrEqual(300);
});

test('nine docs all show: no fold', async ({ relaunch }) => {
  const docs: ArtifactFx[] = Array.from({ length: 9 }, (_, i) => ({
    ...DETECTED_BRANCH,
    id: `d_${i}`,
    kind: 'doc',
    title: `Doc ${i + 1}`,
    ref: '',
    url: `https://wiki.example/doc-${i + 1}`,
    status: '',
    repo: '',
    source: 'user',
  }));
  const { window: page } = await openPlan(relaunch, base(docs));
  await openTask(page, 'T_alerts');
  const docsSection = section(page, 'docs');
  await expect(docsSection.locator(t('ade-links-row'))).toHaveCount(9);
  await expect(docsSection.locator(`${t('ade-links-row')}[data-tier="main"]`)).toHaveCount(0);
  await expect(page.locator(t('ade-links-more'))).toHaveCount(0);
});

test('rows are one tab stop; arrows, Home and End move focus through the sections', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-links-add')).focus();
  await page.keyboard.press('Tab');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('Tab');
  for (const other of await page.locator(t('ade-links-row')).all())
    await expect(other).not.toBeFocused();
  await row(page, 'api!7').focus();
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'api!9')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(row(section(page, 'issue'), 'PAY-130')).toBeFocused();
  await page.keyboard.press('End');
  await expect(row(page, 'https://wiki.example/x')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('Home');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(row(page, 'https://wiki.example/x')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(row(section(page, 'docs'), 'Runbook')).toBeFocused();
});

test('contract: opening a pasted link sends the URL the backend opens', async ({ relaunch }) => {
  const args = contract<{ url: string }>('link-open', 'args:LinkService.OpenExternal');
  const image: ArtifactFx = {
    ...DETECTED_BRANCH,
    id: 'a_img',
    kind: 'doc',
    title: 'Base image',
    ref: '',
    url: args.url,
    status: '',
    repo: '',
    source: 'user',
  };
  const { window: page, control } = await openPlan(relaunch, base([image]));
  await openTask(page, 'T_alerts');
  await row(page, 'Base image').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual(args);
});

test('Enter opens in the browser; Space opens the card, Esc closes it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const runbook = listed().find((a) => a.title === 'Runbook');
  const mr = listed().find((a) => a.title === 'api!9');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: runbook?.url });

  await row(page, 'api!9').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(2);
  expect(calls(control, IPC.linkOpenExternal)[1]?.args).toEqual({ url: mr?.url });

  await row(page, 'Runbook').focus();
  await page.keyboard.press(' ');
  const card = page.locator(t('ade-links-card'));
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await expect(row(page, 'Runbook')).toBeFocused();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(row(page, 'Runbook')).toBeFocused();
  await page.keyboard.press('Shift+F10');
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  // A stray click from Space would add calls.
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(2);
});

test('a click opens the link in the browser, per kind; a link with no url shows its card', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const urlOf = (title: string) => listed().find((a) => a.title === title)?.url ?? '';
  const table: { text: string; url: string }[] = [
    { text: 'PAY-130', url: 'https://acme.atlassian.net/browse/PAY-130' },
    { text: 'PAY-12', url: urlOf('PAY-12') },
    { text: 'api!9', url: urlOf('api!9') },
    { text: 'feat/x', url: urlOf('feat/x') },
    { text: 'Design spec', url: urlOf('Design spec') },
    { text: urlOf('wiki.example/x'), url: urlOf('wiki.example/x') },
  ];
  for (const row of table) {
    const opened = calls(control, IPC.linkOpenExternal).length;
    await openIn(page, row.text);
    await expect.poll(() => calls(control, IPC.linkOpenExternal).length).toBe(opened + 1);
    expect(calls(control, IPC.linkOpenExternal).at(-1)?.args).toEqual({ url: row.url });
    await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  }
});

test('a link with nothing to open shows its card', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base([...listed(), DEPLOYMENT]));
  await openTask(page, 'T_alerts');
  await openIn(page, 'staging');
  await expect(page.locator(t('ade-links-card'))).toBeVisible();
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
});

test('right-click opens the card and opens nothing', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await openCard(page, 'Runbook');
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
  await expect(row(page, 'Runbook')).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
});

test('every row points at the hint', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  const hint = page.locator(t('ade-links-hint'));
  await expect(hint).toContainText('opens the link in the browser');
  const id = await hint.getAttribute('id');
  const rows = page.locator(t('ade-links-row'));
  const n = await rows.count();
  for (let i = 0; i < n; i++)
    await expect(rows.nth(i)).toHaveAttribute('aria-describedby', id ?? '');
});

test('F2 opens the editor, Esc cancels it; Delete removes a stored link, not a detected one', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('F2');
  const input = page.locator(t('ade-links-edit-input'));
  await expect(input).toBeVisible();
  await input.fill('discarded');
  await input.press('Escape');
  await expect(input).toHaveCount(0);
  await expect(page.locator(t('ade-links-card'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskEditLink)).toHaveLength(0);

  await row(page, 'api!7').focus();
  await page.keyboard.press('Delete');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('Delete');
  await expect.poll(() => calls(control, IPC.adeTaskRemoveArtifact)).toHaveLength(1);
  const runbook = listed().find((a) => a.title === 'Runbook');
  expect(calls(control, IPC.adeTaskRemoveArtifact)[0]?.args).toEqual({
    taskId: 'T_alerts',
    id: runbook?.id,
  });
});

test('+ on a focused row opens the add popover', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openTask(page, 'T_alerts');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('+');
  await expect(page.locator(t('ade-links-add-popover'))).toBeVisible();
  await expect(page.locator(t('ade-links-paste'))).toBeFocused();
});

test('slot rows show while artifacts load, then the rest join', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskArtifacts,
      response: { artifacts: [...listed(), DETECTED_CR].map(faced), gaps: [] },
      hold: true,
    },
  ]);
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-links-skeleton'))).toHaveCount(1);
  // The Jira and host slots come from the task, not from Artifacts.
  const slots = page.locator(
    `${t('ade-links-row')}[data-origin="jira"], ${t('ade-links-row')}[data-origin="host"]`,
  );
  await expect(slots.first()).toBeVisible();
  await expect
    .poll(async () => [await slots.count(), await page.locator(t('ade-links-row')).count()])
    .toEqual([expect.any(Number), expect.any(Number)]);
  expect(await page.locator(t('ade-links-row')).count()).toBe(await slots.count());
  // The panel's first task asked too; each release frees one held call.
  await expect(async () => {
    control.release(IPC.adeTaskArtifacts);
    await expect(page.locator(t('ade-links-row'))).toHaveCount(8, { timeout: 1000 });
  }).toPass();
  await expect(page.locator(t('ade-links-skeleton'))).toHaveCount(0);
});

test('own Jira and PR links lead their sections', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, ownPrControl());
  await openTask(page, 'T_alerts');
  await expect(row(section(page, 'changeRequest'), 'Own PR')).toBeVisible();
  const texts = (category: string) =>
    section(page, category).locator(t('ade-links-row')).allTextContents();
  const [first, second] = await texts('changeRequest');
  expect(first).toContain('Own PR');
  expect(second).toContain('api!9');
  const issues = await texts('issue');
  expect(issues.map((x) => x.match(/PAY-\d+/)?.[0])).toEqual(['PAY-130', 'PAY-12']);
});
