import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import {
  expect,
  part,
  settle,
  studioTest,
  style,
  test,
  type UiLocator,
  type UiPage,
  webEval,
  webEvalAll,
} from './fixtures';
import { FIXED_NOW, openPlan } from './support/adeV2';
import { box, left, near, right, TOL } from './support/approvalGeometry';
import { seedApprovals } from './support/approvals';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Every approval-dialog kind lines up on one grid: left edge, content indent, line-1 baseline,
// details column, within 1px.

const t = (id: string) => `[data-testid="${id}"]`;

const midY = async (l: UiLocator) => {
  const b = await box(l);
  return b.y + b.height / 2;
};
// The alphabetic baseline of an element's first text line, measured with a zero-size inline-block
// probe.
async function baseline(l: UiLocator): Promise<number> {
  return webEval(l, (el) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let text: Text | null = null;
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if ((n.textContent ?? '').trim() !== '') {
        text = n as Text;
        break;
      }
    }
    if (!text) throw new Error('no text to measure');
    const parent = text.parentNode as Node;
    const start = (text.textContent ?? '').search(/\S/);
    const first = start > 0 ? text.splitText(start) : text;
    const rest = first.splitText(1);
    const wrap = document.createElement('span');
    parent.insertBefore(wrap, first);
    wrap.appendChild(first);
    const probe = document.createElement('span');
    probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
    wrap.appendChild(probe);
    const y = probe.getBoundingClientRect().top;
    parent.insertBefore(first, wrap);
    wrap.remove();
    first.textContent = (first.textContent ?? '') + (rest.textContent ?? '');
    rest.remove();
    return y;
  });
}

const ORIGIN = {
  client: 'Claude Code 2.1.318',
  cwd: '~/shop',
  task: '',
  step: '',
  source: '',
  session: '',
};

function mk(
  id: string,
  kind: string,
  target: Partial<ApprovalItem['target']>,
  operation: ApprovalItem['operation'],
  payload: unknown,
  seconds = 600,
): ApprovalItem {
  return liveItem(
    {
      id,
      kind,
      createdAt: 0,
      expiresAt: 0,
      origin: ORIGIN,
      target: { name: '', kind: '', color: '', readOnly: false, location: '', ...target },
      operation,
      reason: 'permission',
      agentNote: '',
      payload,
    },
    seconds,
  );
}

const PLAN = {
  estimatedRowsRead: 48210,
  thresholdRows: 10000,
  overThreshold: true,
  issues: [],
  issuesOmitted: 0,
};
const DB = { connectionId: 'c1', enforcement: 'session', reviewResult: false };
const SHOP = {
  name: 'shop db',
  kind: 'postgres',
  color: 'green',
  location: 'db.internal · shop / public',
  readOnly: false,
};

const RESULT = JSON.stringify({
  kind: 'tabular',
  rowCount: 50,
  returned: 6,
  columns: ['country', 'sessions'].map((name) => ({ name, dataType: 'String', typeClass: 'text' })),
  rows: [
    ['DE', '18204'],
    ['NL', '9771'],
    ['FR', '7430'],
    ['ES', '6110'],
    ['IT', '5990'],
    ['PL', '4021'],
  ],
  truncatedCells: 0,
});

function studioItems(): ApprovalItem[] {
  return [
    mk(
      'db.query:1',
      'db.query',
      SHOP,
      { class: 'write', tone: 'caution' },
      {
        ...DB,
        statement: "update orders set status = 'void' where created_at < '2025-01-01'",
        mode: 'write',
        detected: 'write',
        plan: PLAN,
        reviewOffered: true,
      },
      108,
    ),
    mk(
      'db.query:2',
      'db.query',
      {
        name: 'notes db',
        kind: 'sqlite',
        location: '/data/mcp.db',
        color: 'none',
        readOnly: false,
      },
      { class: 'read', tone: 'neutral' },
      {
        ...DB,
        statement: 'select id, body from notes limit 50',
        mode: 'read',
        detected: 'read',
        plan: null,
        reviewOffered: false,
      },
      0,
    ),
    mk(
      'db.exemption:3',
      'db.exemption',
      SHOP,
      { class: 'read', tone: 'danger' },
      {
        ...DB,
        statement: 'select customer_id, sum(total) from orders group by 1',
        mode: 'read',
        detected: 'read',
        reason: 'Monthly revenue report needs the full scan',
        limits: [{ limit: 'statement_timeout', measured: 31000, max: 30000, unit: 'ms' }],
        plan: null,
        reviewOffered: true,
      },
    ),
    mk(
      'db.response:4',
      'db.response',
      {
        name: 'analytics',
        kind: 'clickhouse',
        color: 'violet',
        location: 'ch.internal · events',
        readOnly: false,
      },
      { class: 'read', tone: 'neutral' },
      {
        connectionId: 'c2',
        statement:
          'select country, count() as sessions from events group by country order by 2 desc',
        isError: false,
        bytes: 100,
        alreadyRan: false,
        requested: false,
      },
    ),
    mk(
      'exec.run:5',
      'exec.run',
      {
        name: 'api.staging.acme.dev',
        kind: 'http',
        color: 'amber',
        location: 'Staging',
        readOnly: false,
      },
      { class: 'write', tone: 'caution' },
      {
        ...EXEC_RUN,
        effect: 'write',
        declared: 'write',
        stage: { binary: 'curl', raw: 'curl -X POST https://api.staging.acme.dev/x' },
        request: {
          method: 'POST',
          url: 'https://api.staging.acme.dev/v1/orders?dryRun=true',
          host: 'api.staging.acme.dev',
          environment: { id: 'e1', name: 'Staging', color: 'amber' },
          query: [{ name: 'dryRun', value: 'true' }],
          headers: [
            { name: 'Authorization', value: 'Bearer {{stagingToken}}', masked: true },
            { name: 'Content-Type', value: 'application/json', masked: false },
            { name: 'Idempotency-Key', value: '7f3c…e21', masked: false },
            { name: 'X-Trace', value: 'abc', masked: false },
            { name: 'X-Client', value: 'kira', masked: false },
          ],
          auth: null,
          body: {
            contentType: 'application/json',
            text: '{"orderId":4711,"items":[{"sku":"KS-22","qty":2}]}',
            truncated: false,
            form: null,
          },
          variables: [{ name: 'orderId', value: '4711', secret: false, fromVar: '', saved: false }],
          credentials: [{ name: 'stagingToken', hosts: ['api.staging.acme.dev'], secret: false }],
          followRedirects: false,
          timeoutSeconds: 30,
          kept: [],
          inputs: [],
          reviewOffered: false,
          reviewResult: false,
        },
      },
      250,
    ),
    mk(
      'exec.run:6',
      'exec.run',
      { name: 'prod-eu', kind: 'kubernetes', color: '', location: 'prod-eu', readOnly: false },
      { class: 'read', tone: 'neutral' },
      {
        ...EXEC_RUN,
        effect: 'read',
        declared: 'read',
        stage: {
          binary: 'kubectl',
          raw: 'kubectl get pods -n payments -l app=checkout',
          view: {
            raw: 'kubectl get pods -n payments -l app=checkout',
            tokens: [
              { text: 'kubectl', kind: 'bin' },
              { text: 'get', kind: 'verb' },
              { text: 'pods', kind: 'arg' },
              { text: '-n', kind: 'flag' },
              { text: 'payments', kind: 'value' },
              { text: '-l', kind: 'flag' },
              { text: 'app=checkout', kind: 'value' },
            ],
            fields: [
              {
                field: 'action',
                label: 'Action',
                group: 'action',
                values: [{ parts: [{ text: 'get', kind: 'verb' }] }],
              },
              {
                field: 'kind',
                label: 'Kind',
                group: 'subject',
                values: [{ parts: [{ text: 'pods', kind: 'arg' }] }],
              },
              {
                field: 'namespace',
                label: 'Namespace',
                group: 'target',
                values: [{ parts: [{ text: 'payments', kind: 'value' }] }],
              },
              {
                field: 'selector',
                label: 'Selector',
                group: 'target',
                values: [{ parts: [{ text: 'app=checkout', kind: 'value' }] }],
              },
            ],
          },
        },
        reviewOffered: true,
      },
      0,
    ),
    mk(
      'script.run:7',
      'script.run',
      {
        name: 'reindex orders',
        kind: 'script',
        location: '~/shop/ops',
        color: 'none',
        readOnly: false,
      },
      { class: 'run', tone: 'caution' },
      {
        scriptId: 's1',
        description: '',
        command: './scripts/reindex.sh --table orders --concurrently',
        cwd: '~/shop/ops',
        params: [{ name: 'table', value: 'orders', secret: false, saved: false, fromVar: '' }],
        env: [{ name: 'PGPASSWORD', value: '', secret: true, saved: true, fromVar: '' }],
      },
      0,
    ),
    curlResponse('9'),
    kubectlResponse('11'),
  ];
}

const CURL_RESULT = JSON.stringify({
  orders: [
    { id: 1, total: 12.5 },
    { id: 2, total: 7 },
  ],
});
const KUBE_RESULT = 'NAME READY STATUS\ncheckout-1 1/1 Running\ncheckout-2 1/1 Running\n';

const EXEC_RUN = {
  raw: '',
  outside: false,
  facts: [],
  server: '',
  reviewOffered: false,
  reviewResult: false,
};

const EXEC_RESPONSE = {
  tool: 'curl',
  effect: 'read',
  server: '',
  command: [],
  isError: false,
  bytes: 0,
  requested: false,
  reason: 'setting',
  exitCode: null,
  response: null,
};

function curlResponse(id: string): ApprovalItem {
  return mk(
    `exec.response:${id}`,
    'exec.response',
    {
      name: 'api.staging.acme.dev',
      kind: 'http',
      color: 'amber',
      location: 'Staging',
      readOnly: false,
    },
    { class: 'read', tone: 'neutral' },
    {
      ...EXEC_RESPONSE,
      bytes: CURL_RESULT.length,
      response: {
        method: 'GET',
        url: 'https://api.staging.acme.dev/v1/orders',
        host: 'api.staging.acme.dev',
        environment: { id: 'e1', name: 'Staging', color: 'amber' },
        status: 200,
        statusText: '200 OK',
        isError: false,
        bytes: CURL_RESULT.length,
        rawBytes: 0,
        class: 'read',
        reason: 'setting',
        masked: [],
        request: { headers: [], body: null, variables: [], kept: [] },
      },
    },
  );
}

function kubectlResponse(id: string): ApprovalItem {
  return mk(
    `exec.response:${id}`,
    'exec.response',
    { name: 'prod-eu', kind: 'kubernetes', color: '', location: 'prod-eu', readOnly: false },
    { class: 'read', tone: 'neutral' },
    {
      ...EXEC_RESPONSE,
      tool: 'kubectl',
      command: ['kubectl', 'get', 'pods', '-n', 'payments'],
      bytes: KUBE_RESULT.length,
      exitCode: 0,
    },
  );
}

async function show(page: UiPage, item: ApprovalItem) {
  await pushApprovals(page, [item]);
  const dialog = page.locator(t('approvals-dialog'));
  await expect(dialog.locator(t(`approval-item-${item.id}`))).toBeVisible();
  await expect(dialog.locator('[data-kind]')).toHaveCount(1);
  if (item.kind === 'db.response')
    await expect(page.locator(t('db-mcp-preview-row')).first()).toBeVisible();
  if (item.kind === 'exec.response')
    await expect(page.locator(t('exec-review-result'))).toBeVisible();
  await settle(page, 'late content of the item lays out before it is measured', 500);
}

async function checkItems(page: UiPage, items: ApprovalItem[]) {
  // Accumulators live for one call (one viewport): sharing them across tests mixes viewports.
  const acc = { approveRights: [] as number[], dtX: [] as number[], ddX: [] as number[] };
  for (const it of items) {
    await show(page, it);
    await checkItem(page, acc);
  }
}

async function checkItem(
  page: UiPage,
  { approveRights, dtX, ddX }: { approveRights: number[]; dtX: number[]; ddX: number[] },
) {
  const dialog = page.locator(t('approvals-dialog'));
  const titleX = await left(dialog.locator('[data-slot="dialog-title"]'));
  const sections = dialog.locator('[data-kind]');
  for (let n = 0; n < (await sections.count()); n++) {
    const item = sections.nth(n);
    const itemBox = await box(item);
    const kind = (await item.getAttribute('data-kind')) ?? String(n);
    const op = item.locator(t('approval-operation'));
    const approve = dialog.locator(`[data-testid^="approval-approve-"]`);
    near(itemBox.x, titleX, `${kind} item left vs dialog title`);
    near(await left(op), titleX, `${kind} op left vs dialog title`);
    near(
      await left(item.locator(t('approval-target')).locator(':scope > *').first()),
      titleX,
      `${kind} target left`,
    );
    near(await right(approve), itemBox.x + itemBox.width, `${kind} approve right vs item right`);
    approveRights.push(await right(approve));
    const countdown = item.locator(t('approval-countdown'));
    if (await countdown.count())
      near(await right(countdown), itemBox.x + itemBox.width, `${kind} countdown right`);
    // A4: badge row shares one baseline
    const base = await baseline(op);
    const facts = item.locator(
      `${t('approval-fact')}, [data-testid$="-approval-kept"], [data-testid$="-approval-kept-writes"]`,
    );
    for (let i = 0; i < (await facts.count()); i++) {
      near(await baseline(facts.nth(i)), base, `${kind} fact ${i} baseline`);
    }
    // A6: footer centres and gaps
    const deny = dialog.locator(`[data-testid^="approval-deny-"]`);
    const centre = await midY(approve);
    near(await midY(deny), centre, `${kind} deny centre`);
    near((await left(approve)) - (await right(deny)), 6, `${kind} deny/approve gap`);
    for (const sel of ['db-mcp-approval-review-result', 'exec-approval-review-result']) {
      const l = dialog.locator(t(sel));
      if (await l.count()) near(await midY(l), centre, `${kind} ${sel} centre`);
    }
    const body = item.locator(t('approval-body'));
    if (await body.count()) {
      const framed =
        (await body.getAttribute('data-sections')) === null
          ? body
          : body.locator('[data-approval-box]');
      for (let i = 0; i < (await framed.count()); i++) {
        const frame = framed.nth(i);
        near((await box(frame)).x, titleX, `${kind} body box ${i} left`);
        near(
          await left(frame.locator(':scope > *').first()),
          titleX + 13,
          `${kind} body box ${i} indent`,
        );
      }
    }
    const toggle = item.locator(t('approval-details-toggle'));
    if (await toggle.count()) {
      await toggle.click();
      const details = item.locator(`${t('approval-details-section')} ${t('approval-details')}`);
      // The list's own children alternate term and definition; nested lists stay out.
      const dts = details.locator(':scope > :nth-child(2n+1)');
      const dds = details.locator(':scope > :nth-child(2n)');
      for (let i = 0; i < (await dts.count()); i++) {
        const dt = dts.nth(i);
        near(await left(dt), await left(dts.first()), `${kind} dt ${i} x`);
        dtX.push(await left(dt));
        const dd = dds.nth(i);
        ddX.push(await left(dd));
        near(await left(dd), await left(dds.first()), `${kind} dd ${i} x`);
        near(await baseline(dt), await baseline(dd), `${kind} dt ${i} baseline`);
      }
      await toggle.click();
    }
  }
  expect(new Set(approveRights.map(Math.round)).size).toBeLessThanOrEqual(1);
  for (const x of [...dtX, ...ddX]) expect(x).toBeGreaterThan(0);
}

studioTest.describe('approval dialog alignment (Studio)', () => {
  studioTest.use({ viewport: { width: 1400, height: 900 } });

  studioTest('every Studio kind lines up', { tag: '@web' }, async ({ relaunch }) => {
    const items = studioItems();
    const { window: page } = await relaunch({
      control: [
        {
          channel: IPC.dbMcpPendingResponse,
          args: { requestId: '9' },
          response: { requestId: '9', text: CURL_RESULT, isError: false, raw: '', keep: [] },
        },
        {
          channel: IPC.dbMcpPendingResponse,
          args: { requestId: '4' },
          response: { requestId: '4', text: RESULT, isError: false, raw: '', keep: [] },
        },
        {
          channel: IPC.dbMcpPendingResponse,
          args: { requestId: '11' },
          response: { requestId: '11', text: KUBE_RESULT, isError: false, raw: '', keep: [] },
        },
      ],
    });
    const byId = (id: string) => {
      const it = items.find((i) => i.id === id);
      if (!it) throw new Error(`no item ${id}`);
      return it;
    };
    const dialog = page.locator(t('approvals-dialog'));
    await show(page, byId('db.query:1'));
    await expect(dialog).toBeVisible();
    await expect(dialog.locator(part('editor-line')).first()).toBeVisible();
    await checkItems(page, items);

    const titleX = await left(dialog.locator('[data-slot="dialog-title"]'));
    const indent = titleX + 13;
    const item = (id: string) => dialog.locator(t(`approval-item-${id}`));

    // A8: tabs right column
    async function checkTabs(it: UiLocator) {
      const tabs = it.locator('[data-slot="secondary-tabs"]');
      const framed = await box(it.locator('[data-approval-box]:has([data-slot="secondary-tabs"])'));
      near(await right(tabs), framed.x + framed.width - 13, 'tabs right vs box inner right');
      const first = it
        .locator(`${part('editor-line')}, [data-testid="db-mcp-preview-column"]`)
        .first();
      near(await midY(tabs), await midY(first), 'tabs centre vs first line');
      const content = it
        .locator('[data-testid="db-mcp-approval-statement"], [data-testid="db-mcp-preview-table"]')
        .first();
      expect(await left(tabs)).toBeGreaterThanOrEqual((await right(content)) - TOL);
    }
    // A11: flush editor
    async function checkFlush(it: UiLocator) {
      const colours = await webEvalAll(
        it.locator(`${part('editor')}, ${part('editor-background')}`),
        (els) => els.map((e) => `${e.className}=${getComputedStyle(e).backgroundColor}`),
      );
      expect(
        colours.filter((c) => !c.endsWith('=rgba(0, 0, 0, 0)')),
        'opaque editor layers',
      ).toEqual([]);
      const margin = it.locator(`${part('editor')} ${part('editor-margin-area')}`).first();
      if (await margin.count()) expect((await box(margin)).width).toBeLessThanOrEqual(TOL);
    }

    await show(page, byId('db.query:1'));
    const q1 = item('db.query:1');
    near(await left(q1.locator(part('editor-line')).first()), indent, 'query code x');
    await checkTabs(q1);
    await checkFlush(q1);
    const stmt = q1.locator(t('db-mcp-approval-statement'));
    const fontSize = await style(q1.locator(part('editor-line')).first(), 'font-size').then(
      Number.parseFloat,
    );
    const lines = await q1.locator(part('editor-line')).count();
    near((await box(stmt)).height, lines * Math.round(1.5 * fontSize), 'statement height');
    near(
      (await box(q1.locator(part('editor-line')).first())).y,
      (await box(stmt)).y,
      'first line top',
    );

    await show(page, byId('exec.run:6'));
    const kube = item('exec.run:6');
    near(await left(kube.locator(t('exec-approval-fields'))), indent, 'kubectl argv x');
    await show(page, byId('script.run:7'));
    near(
      await left(item('script.run:7').locator(t('db-mcp-approval-script-command'))),
      indent,
      'script code x',
    );
    await show(page, byId('db.response:4'));
    const resp = item('db.response:4');
    near(
      await left(resp.locator(t('db-mcp-preview-column')).first()),
      indent + 24,
      'table first column x (after the chevron column)',
    );
    await checkTabs(resp);
    await show(page, byId('exec.response:11'));
    const kubeResp = item('exec.response:11');
    near(await left(kubeResp.locator(t('exec-review-result'))), indent, 'kubectl result x');
    await show(page, byId('exec.run:5'));
    const api = item('exec.run:5');
    near(await left(api.locator(t('api-approval-url'))), indent, 'curl url x');
    near(await left(api.locator(part('editor-line')).first()), indent, 'curl body x');
    near(
      await left(api.locator(t('approval-more'))),
      await left(api.locator(t('api-approval-headers'))),
      'headers +N more x',
    );
    await checkFlush(api);

    await show(page, byId('exec.response:9'));
    const plain = item('exec.response:9');
    near(await left(plain.locator(t('exec-review-result'))), indent, 'curl result x');
    await checkFlush(plain);

    await show(page, byId('db.query:1'));
    // A7: countdown width stays put across ticks
    const cd = item('db.query:1').locator(t('approval-countdown'));
    expect(await style(cd, 'font-variant-numeric')).toContain('tabular-nums');
    const w1 = (await box(cd)).width;
    await settle(page, 'the countdown ticks at least once', 1200);
    near((await box(cd)).width, w1, 'countdown width across ticks');
  });
});

test.describe('approval dialog alignment (Space)', () => {
  test.use({ viewport: { width: 1400, height: 900 } });

  test('task requests line up', { tag: '@web' }, async ({ relaunch }) => {
    const [create] = contract<ApprovalItem[]>(
      'ade-orchestrator',
      'ApprovalsService.List#taskCreate',
    );
    if (!create) throw new Error('contracts have no items');
    const items = [liveItem(create, 570, FIXED_NOW)];
    const { window: page } = await openPlan(relaunch, seedApprovals(items));
    const dialog = page.locator(t('approvals-dialog'));
    await expect(dialog).toBeVisible();
    await checkItems(page, items);
    await show(page, liveItem(create, 570, FIXED_NOW));

    const titleX = await left(dialog.locator('[data-slot="dialog-title"]'));
    const indent = titleX + 13;
    const brief = dialog.locator(t('ade-task-create-brief')).getByRole('paragraph').first();
    near(await left(brief), indent, 'brief x');
  });
});
