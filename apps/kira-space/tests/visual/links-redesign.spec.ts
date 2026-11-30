import type { Locator, Page } from '@playwright/test';
import { expect, test } from '../ui/fixtures';
import { adeBoard, openDetails, openPlan, openTask } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';
import { settleFonts } from './studio/support/settle';

// P763: owner evidence of the links redesign. Realistic task, 14 links (plus a 24-link, 10-PR wide case), at deviceScaleFactor 2. Run on the
// chapter tip before P763 for the before set and on the P763 tip for the after set, with --update-snapshots
// both times; the PNGs are copied to docs/v0.3.27/plans/P763-shots/ and the local snapshot directory is
// deleted. Never a baseline: PR CI records the repo's own baselines. Fields the old UI ignores (category,
// face) are sent anyway so the same file runs in both trees.

// The relaunch fixture reads the scale from its options, not from test.use, and a viewport set later
// resets it; both go in at launch.
const open = (
  relaunch: Parameters<typeof openPlan>[0],
  extra: Parameters<typeof openPlan>[1],
  viewport: { width: number; height: number },
) => openPlan((options) => relaunch({ ...options, deviceScaleFactor: 2, viewport }), extra);

interface Face {
  host: string;
  hostKind: string;
  primary: string;
  mono: boolean;
  secondary: string;
}
const face = (host: string, primary: string, mono = false): Face => ({
  host,
  hostKind: 'web',
  primary,
  mono,
  secondary: '',
});
const JIRA = {
  key: 'KIRA-1291',
  url: 'https://acme.atlassian.net/browse/KIRA-1291',
  face: face('acme.atlassian.net', 'KIRA-1291', true),
};

interface Row {
  kind: string;
  category: string;
  title: string;
  url: string;
  status: string;
  source: string;
  face: Face;
  ref?: string;
  repo?: string;
}
const ROWS: Row[] = [
  {
    kind: 'changeRequest',
    category: 'changeRequest',
    title: 'Retry policy for webhooks',
    url: 'https://github.com/acme/api/pull/412',
    status: 'merged',
    source: 'git',
    repo: 'api',
    ref: 'api#412',
    face: face('github.com/acme/api', 'Retry policy for webhooks'),
  },
  {
    kind: 'changeRequest',
    category: 'changeRequest',
    title: 'Webhook retry UI',
    url: 'https://github.com/acme/web/pull/88',
    status: 'open',
    source: 'git',
    repo: 'web',
    ref: 'web#88',
    face: face('github.com/acme/web', 'Webhook retry UI'),
  },
  {
    kind: 'issue',
    category: 'issue',
    title: 'PAY-130',
    url: 'https://acme.atlassian.net/browse/PAY-130',
    status: '',
    source: 'user',
    face: face('acme.atlassian.net', 'PAY-130', true),
  },
  {
    kind: 'issue',
    category: 'issue',
    title: 'Duplicate charge on retry',
    url: 'https://github.com/acme/api/issues/390',
    status: 'closed',
    source: 'user',
    repo: 'api',
    ref: 'api#390',
    face: face('github.com/acme/api', 'Duplicate charge on retry'),
  },
  {
    kind: 'branch',
    category: 'branch',
    title: 'feat/webhook-retry',
    url: 'https://github.com/acme/api/tree/feat/webhook-retry',
    status: 'pushed',
    source: 'git',
    repo: 'api',
    ref: 'feat/webhook-retry',
    face: {
      host: 'github.com/acme/api',
      hostKind: 'code',
      primary: 'feat/webhook-retry',
      mono: true,
      secondary: '',
    },
  },
  {
    kind: 'deployment',
    category: 'deployment',
    title: 'staging',
    url: '',
    status: 'deployed',
    source: 'git',
    repo: 'api',
    ref: 'a41c9e2',
    face: { host: '', hostKind: '', primary: 'staging', mono: false, secondary: 'a41c9e2' },
  },
  {
    kind: 'doc',
    category: 'docs',
    title: 'Retry policy',
    url: 'https://www.notion.so/acme/retry-policy',
    status: '',
    source: 'user',
    face: face('notion.so', 'Retry policy'),
  },
  {
    kind: 'doc',
    category: 'docs',
    title: 'Runbook',
    url: 'https://acme.atlassian.net/wiki/spaces/PAY/pages/88213/Runbook',
    status: '',
    source: 'agent',
    face: face('acme.atlassian.net', 'wiki/spaces/PAY/pages/88213/Runbook', true),
  },
  {
    kind: 'link',
    category: 'chat',
    title: 'acme.slack.com/archives/C1/p2',
    url: 'https://acme.slack.com/archives/C1/p2',
    status: '',
    source: 'user',
    face: face('acme.slack.com', 'archives/C1/p2', true),
  },
  {
    kind: 'link',
    category: 'chat',
    title: 'teams.microsoft.com/l/message/x',
    url: 'https://teams.microsoft.com/l/message/x',
    status: '',
    source: 'user',
    face: face('teams.microsoft.com', 'l/message/x', true),
  },
  {
    kind: 'link',
    category: 'design',
    title: 'Retry dialog',
    url: 'https://www.figma.com/file/abc',
    status: '',
    source: 'user',
    face: face('figma.com', 'Retry dialog'),
  },
  {
    kind: 'link',
    category: 'other',
    title: 'status.acme.io/health',
    url: 'https://status.acme.io/health',
    status: '',
    source: 'user',
    face: face('status.acme.io', 'health', true),
  },
  {
    kind: 'link',
    category: 'other',
    title: 'grafana.acme.io/d/retries',
    url: 'https://grafana.acme.io/d/retries',
    status: '',
    source: 'user',
    face: face('grafana.acme.io', 'd/retries', true),
  },
];

// Eight more merged and open PRs on top of the two in ROWS: ten in all.
const MORE_PRS: Row[] = Array.from({ length: 8 }, (_, i) => ({
  kind: 'changeRequest',
  category: 'changeRequest',
  title: `Retry hardening ${i + 1}`,
  url: `https://github.com/acme/api/pull/${420 + i}`,
  status: i % 2 ? 'open' : 'merged',
  source: 'git',
  repo: 'api',
  ref: `api#${420 + i}`,
  face: face('github.com/acme/api', `Retry hardening ${i + 1}`),
}));

const artifacts = (rows: Row[] = ROWS) =>
  rows.map((r, i) => ({
    id: r.source === 'git' ? '' : `a_${i}`,
    ref: '',
    repo: '',
    sessionId: '',
    createdAt: 0,
    ...r,
  }));

const control = (taskId: string, rows: Row[] = ROWS) => [
  {
    channel: IPC.adeTaskBoard,
    response: adeBoard((b) => {
      for (const task of b.tasks) Object.assign(task, { jira: JIRA });
      void taskId;
    }),
  },
  { channel: IPC.adeTaskArtifacts, response: { artifacts: artifacts(rows), gaps: [] } },
];

async function shot(page: Page, target: Locator, name: string): Promise<void> {
  await settleFonts(page);
  await page.mouse.move(2, 2);
  await expect(target).toHaveScreenshot(`${name}.png`, { scale: 'device' });
}

test('links: wide Details tab', async ({ relaunch }) => {
  const { window: page } = await open(relaunch, control('T_alerts'), {
    width: 1500,
    height: 1000,
  });
  await openDetails(page);
  const strip = page.locator('[data-testid="ade-links"]');
  await expect(strip).toBeVisible();
  await expect(
    page.locator('[data-testid="ade-links-row"], [data-testid="ade-links-pill"]').first(),
  ).toBeVisible();
  const cols = await page
    .locator('[data-testid="ade-links-row"]')
    .evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().left))).size);
  console.log(`COLUMNS wide ${cols}`);
  await shot(page, strip, 'links-wide-details');
});

test('links: wide Details tab, ten pull requests', async ({ relaunch }) => {
  const rows = [...ROWS.slice(0, 2), ...MORE_PRS, ...ROWS.slice(2)];
  const { window: page } = await open(relaunch, control('T_alerts', rows), {
    width: 1500,
    height: 1000,
  });
  await openDetails(page);
  const strip = page.locator('[data-testid="ade-links"]');
  await expect(strip).toBeVisible();
  await expect(page.locator('[data-testid="ade-links-row"]').first()).toBeVisible();
  await shot(page, strip, 'links-wide-details-10pr');
});

for (const [name, width] of [
  ['medium', 1100],
  ['narrow', 420],
] as const) {
  test(`links: ${name} dialog`, async ({ relaunch }) => {
    const { window: page } = await open(relaunch, control('T_auth'), {
      width,
      height: 2400,
    });
    await openTask(page, 'T_auth');
    await page.locator('[data-testid="ade-step-back"]').click();
    const dialog = page.locator('[data-testid="ade-stage-dialog"]');
    await expect(dialog.locator('[data-testid="ade-stage-links"]')).toBeVisible();
    const cols = await dialog
      .locator('[data-testid="ade-links-row"]')
      .evaluateAll(
        (els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().left))).size,
      );
    console.log(`COLUMNS ${name} ${cols}`);
    await shot(page, dialog, `links-${name}-dialog`);
  });
}
