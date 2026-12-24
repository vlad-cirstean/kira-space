import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, part, style, studioTest as test, type UiLocator, type UiPage } from '../fixtures';
import { box, left, near, right, TOL } from '../support/approvalGeometry';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { withTimes } from './support/keptTimes';

test.use({ viewport: { width: 1400, height: 900 } });

const t = (id: string) => `[data-testid="${id}"]`;
const BOX = '[data-approval-box]';

async function allNear(ls: UiLocator, measure: (l: UiLocator) => Promise<number>, what: string) {
  const n = await ls.count();
  expect(n, `${what}: count`).toBeGreaterThan(0);
  const first = await measure(ls.first());
  for (let i = 1; i < n; i++) near(await measure(ls.nth(i)), first, `${what} ${i}`);
}

const USER_VALUE = 'e2e-user-value';
const KUBE = 'e2e-exec-kube-select';
const REVIEW = 'e2e-review-request';
const userValue = (key: string) =>
  contract<ApprovalItem[]>(USER_VALUE, `ApprovalsService.List#${key}`)[0] as ApprovalItem;

interface Input {
  name: string;
  keepMinutes: number;
  origin: string;
  state: string;
}
const INPUT_SPECS: Pick<Input, 'name' | 'keepMinutes'>[] = [
  { name: 'pin', keepMinutes: 5 },
  { name: 'otp', keepMinutes: 60 },
  { name: 'partner_key_for_the_staging_tenant', keepMinutes: 5 },
  { name: 'key', keepMinutes: 60 },
];
function inputsOf(count: number, state = 'needed'): Input[] {
  return INPUT_SPECS.slice(0, count).map((s) => ({
    ...s,
    origin: 'http://127.0.0.1:1',
    state,
  }));
}
function withInputs(it: ApprovalItem, inputs: Input[]): ApprovalItem {
  const payload = structuredClone(it.payload) as { request: { inputs: Input[] } };
  payload.request.inputs = inputs;
  return liveItem({ ...it, payload });
}
const card = (page: UiPage, it: ApprovalItem) => page.locator(t(`approval-item-${it.id}`));

async function boxIds(c: UiLocator): Promise<string[]> {
  const boxes = await c.locator(t('approval-body')).locator(BOX).all();
  return Promise.all(boxes.map(async (e) => (await e.getAttribute('data-testid')) ?? ''));
}

// The inputs alone: each one's reveal button and wrappers share the prefix.
const FIELDS =
  '[data-testid^="api-input-"]:not([data-testid$="-reveal"]):not([data-testid$="-field"]):not([data-testid$="-group"])';

for (const count of [1, 2, 3, 4]) {
  test(`value rows align: ${count} row(s), mixed name lengths`, async ({ relaunch }) => {
    const it = withInputs(userValue('needed'), inputsOf(count));
    const { window: page } = await relaunch({ control: [] });
    await pushApprovals(page, [it]);
    const panel = card(page, it).locator(t('api-approval-inputs'));
    await expect(panel).toBeVisible();
    const rows = panel.locator('[data-testid^="api-approval-input-"]');
    await expect(rows).toHaveCount(count);
    await allNear(panel.locator(FIELDS), left, 'field left');
    await allNear(panel.locator(FIELDS), right, 'field right');
    await allNear(panel.locator(`${part('field-label')}`), left, 'label left');
    const labels = panel.locator(`${part('field-label')}`);
    const fields = panel.locator(FIELDS);
    for (let i = 0; i < count; i++) {
      expect(await right(labels.nth(i))).toBeLessThanOrEqual((await left(fields.nth(i))) + TOL);
    }
    if (count === 1)
      expect(await left(fields.first())).toBeGreaterThan(await right(labels.first()));
  });
}

async function openStoredRow(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const needed = inputsOf(2);
  const stored: Input = {
    name: 'saved',
    keepMinutes: 5,
    origin: 'http://127.0.0.1:1',
    state: 'stored',
  };
  const it = withInputs(userValue('needed'), [needed[0] as Input, stored]);
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await c.locator(`${t('api-approval-input-replace')} [data-slot="collapsible-trigger"]`).click();
  const content = c.locator(`${t('api-approval-input-replace')} [data-slot="collapsible-content"]`);
  await expect(content).toBeVisible();
  return { c, content, needed };
}

test('an opened stored row puts its field in the same column', async ({ relaunch }) => {
  const { c, needed } = await openStoredRow(relaunch);
  const needField = c.locator(t(`api-input-${needed[0]?.name}`));
  const storedField = c.locator(t('api-input-saved'));
  near(await left(storedField), await left(needField), 'stored field left');
  near(await right(storedField), await right(needField), 'stored field right');
});

test('an opened stored row is laid out as a grid', { tag: '@web' }, async ({ relaunch }) => {
  const { content } = await openStoredRow(relaunch);
  expect(await style(content, 'display')).toBe('grid');
});

test('curl card: kept, request, values, select boxes in order, 8px apart', async ({ relaunch }) => {
  const base = userValue('needed');
  const payload = structuredClone(base.payload) as {
    select: string;
    keeps: string[];
    request: { kept: { pending: boolean }[] };
  };
  payload.select = '.items | map(.name)';
  payload.keeps = ['first'];
  for (const k of payload.request.kept) k.pending = false;
  const it = withInputs(withTimes({ ...base, payload } as ApprovalItem), inputsOf(2));
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(c.locator(t('exec-approval-box-select'))).toBeVisible();
  expect(await boxIds(c)).toEqual([
    'exec-approval-box-kept',
    'exec-approval-box-request',
    'exec-approval-box-inputs',
    'exec-approval-box-select',
  ]);
  const dialog = page.locator(t('approvals-dialog'));
  const titleX = await left(dialog.locator('[data-slot="dialog-title"]'));
  const boxes = c.locator(t('approval-body')).locator(BOX);
  const n = await boxes.count();
  const firstRight = await right(boxes.first());
  for (let i = 0; i < n; i++) {
    near(await left(boxes.nth(i)), titleX, `box ${i} left`);
    near(await right(boxes.nth(i)), firstRight, `box ${i} right`);
    if (i > 0) {
      const prev = await box(boxes.nth(i - 1));
      near((await box(boxes.nth(i))).y - (prev.y + prev.height), 8, `gap before box ${i}`);
    }
  }
  for (const out of ['approval-signals', 'approval-details-section', 'approval-operation']) {
    const l = c.locator(t(out));
    if (await l.count()) expect(await c.locator(`[data-approval-box] ${t(out)}`).count()).toBe(0);
  }
});

test('curl card with no kept or values has the request box only', async ({ relaunch }) => {
  const it = liveItem(userValue('needed'));
  const payload = structuredClone(it.payload) as {
    request: { kept: unknown[]; inputs: unknown[] };
  };
  payload.request.kept = [];
  payload.request.inputs = [];
  const plain = liveItem({ ...it, payload });
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [plain]);
  await expect(card(page, plain).locator(t('exec-approval-box-request'))).toBeVisible();
  expect(await boxIds(card(page, plain))).toEqual(['exec-approval-box-request']);
});

test('DB query: kept, statement with parameters, select boxes', async ({ relaunch }) => {
  const base = contract<ApprovalItem[]>(
    'dbmcp-query-select-kept',
    'ApprovalsService.List',
  )[0] as ApprovalItem;
  const payload = structuredClone(base.payload) as { params: unknown[]; placeholders: string[] };
  payload.params = ['42'];
  payload.placeholders = ['$1'];
  const it = withTimes({ ...base, payload } as ApprovalItem);
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(c.locator(t('db-approval-box-select'))).toBeVisible();
  expect(await boxIds(c)).toEqual([
    'db-approval-box-kept',
    'db-approval-box-statement',
    'db-approval-box-select',
  ]);
  await expect(
    c.locator(`${t('db-approval-box-statement')} ${t('db-approval-params')}`),
  ).toBeVisible();
});

test('kubectl read: command and select boxes', async ({ relaunch }) => {
  const it = liveItem(
    contract<ApprovalItem[]>(KUBE, 'ApprovalsService.List#list')[0] as ApprovalItem,
  );
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(c.locator(t('exec-approval-box-select'))).toBeVisible();
  expect(await boxIds(c)).toEqual(['exec-approval-box-command', 'exec-approval-box-select']);
});

test('exec review: result box first, request box last', async ({ relaunch }) => {
  const it = liveItem(
    contract<ApprovalItem[]>(REVIEW, 'ApprovalsService.List#kubectl')[0] as ApprovalItem,
  );
  const held = contract<Record<string, unknown>>(REVIEW, 'DbMcpService.PendingResponse#kubectl');
  const { window: page } = await relaunch({
    control: [{ channel: IPC.dbMcpPendingResponse, response: held }],
  });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(c.locator(t('exec-review-box-request'))).toBeVisible();
  expect(await boxIds(c)).toEqual(['exec-review-box-result', 'exec-review-box-request']);
  await expect(
    c.locator(`${t('exec-review-box-result')} [data-slot="secondary-tabs"]`),
  ).toHaveCount(0);
});

test('script runs keep the single approval-body box', async ({ relaunch }) => {
  const origin = {
    client: 'Claude Code 2.1.318',
    cwd: '~/shop',
    task: '',
    step: '',
    source: '',
    session: '',
  };
  const target = { name: 'x', kind: '', color: '', readOnly: false, location: '' };
  const mk = (id: string, kind: string, operation: ApprovalItem['operation'], payload: unknown) =>
    liveItem({
      id,
      kind,
      createdAt: 0,
      expiresAt: 0,
      origin,
      target,
      operation,
      reason: 'permission',
      agentNote: '',
      payload,
    });
  const items = [
    mk(
      'script.run:7',
      'script.run',
      { class: 'run', tone: 'caution' },
      {
        scriptId: 's1',
        description: '',
        command: './scripts/reindex.sh --table orders',
        cwd: '~/shop/ops',
        params: [{ name: 'table', value: 'orders', secret: false, saved: false, fromVar: '' }],
        env: [],
      },
    ),
  ];
  const { window: page } = await relaunch({ control: [] });
  for (const it of items) {
    await pushApprovals(page, [it]);
    const c = card(page, it);
    await expect(c.locator(t('approval-body'))).toBeVisible();
    await expect(c.locator(BOX)).toHaveCount(1);
    await expect(c.locator(t('approval-body'))).toHaveAttribute('data-approval-box', '');
  }
});
