import { otherDriver, selectedText } from '@workbench/testing/ui/driver/web';
import { expect, part, scroll, style, test, type UiPage, webEval } from './fixtures';
import {
  archivedTaskFx,
  FIXED_NOW,
  openArchivedActivity,
  openPlan,
  openTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import type { ControlSnapshot } from './support/types';

// A proof is a task folder proofs/<slug>/; the contract masks ids and times, so specs fill them.

const HOUR = 3_600_000;

interface ProofFx {
  proofId: string;
  name: string;
  slug: string;
  closedAt: number;
  sessionId: string;
  steps: { id: string; ordinal: number; view: string }[];
  [key: string]: unknown;
}

function proofs(closedAt = FIXED_NOW - 2 * HOUR): ProofFx[] {
  const fx = contract<{ proofs: ProofFx[] }>('ade-proof-chain', 'AdeTaskService.TaskProofs#chain');
  return fx.proofs.map((p) => ({
    ...p,
    proofId: 'P_login',
    sessionId: '',
    closedAt,
    linkedAt: closedAt,
    steps: p.steps.map((st, i) => ({ ...st, id: `s${i + 1}` })),
  }));
}

/** A second proof with a table step only. */
function otherProof(closedAt: number): ProofFx {
  const base = proofs()[0] as ProofFx;
  return {
    ...base,
    proofId: 'P_other',
    name: 'Perf checks',
    closedAt,
    linkedAt: closedAt,
    steps: base.steps.filter((s) => s.view !== 'markdown'),
  };
}

function note(taskId: string, createdAt: number) {
  const fx = contract<{ handovers: Record<string, unknown>[] }>(
    'ade-proof-chain',
    'AdeTaskService.Handovers#chain',
  );
  return fx.handovers.map((h, i) => ({
    ...h,
    id: `h_${i}`,
    taskId,
    createdAt,
    updatedAt: createdAt,
  }));
}

const proofsSnapshot = (list: ProofFx[]): ControlSnapshot => ({
  channel: IPC.adeTaskProofs,
  response: { proofs: list },
});
const notesSnapshot = (taskId: string, createdAt: number): ControlSnapshot => ({
  channel: IPC.adeTaskHandovers,
  response: { handovers: note(taskId, createdAt) },
});
const markdownStep: ControlSnapshot = {
  channel: IPC.proofStep,
  response: contract('ade-proof-chain', 'ProofService.Step#markdown'),
};
async function openChain(page: UiPage, taskId = 'T_alerts'): Promise<void> {
  await openTask(page, taskId);
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-task-chain'))).toBeVisible();
}

async function expandProof(page: UiPage, slug = 'login-checks'): Promise<void> {
  const entry = page.locator(`${t('ade-proof-entry')}[data-slug="${slug}"]`);
  await entry.locator(t('ade-proof-toggle')).click();
  await expect(entry.locator(t('ade-proof-toggle'))).toHaveAttribute('aria-expanded', 'true');
}

const kinds = async (page: UiPage) =>
  Promise.all(
    (await page.locator(`${t('ade-task-chain')} [data-kind]`).all()).map((e) =>
      e.getAttribute('data-kind', { timeout: 500 }).catch(() => null),
    ),
  );

test('Activity holds the task chain, not the links, with the Timeline toggle in its header', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(proofs()), markdownStep]);
  await openChain(page);
  const sections = page.locator(
    `${t('ade-activity-tab')} > :is(${t('ade-links')}, ${t('ade-task-chain')})`,
  );
  const order = await Promise.all((await sections.all()).map((e) => e.getAttribute('data-testid')));
  expect(order).toEqual(['ade-task-chain']);
  await expect(
    page.locator(`${t('ade-task-chain')} ${t('ade-details-timeline-toggle')}`),
  ).toBeVisible();
});

test('contract: the chain mixes a note and a proof newest first', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    proofsSnapshot(proofs()),
    notesSnapshot('T_alerts', FIXED_NOW - HOUR),
    markdownStep,
  ]);
  await openChain(page);
  await expect.poll(() => kinds(page)).toEqual(['handover', 'proof']);
  await expandProof(page);
  const entry = page.locator(t('ade-proof-entry'));
  await expect(entry.locator(t('ade-proof-name'))).toHaveText('Login checks');
  await expect(entry.locator(t('ade-proof-path'))).toHaveText('proofs/login-checks');
  await expect(entry.locator(t('ade-proof-step'))).toHaveCount(2);
  await expect(entry.locator(`${t('ade-proof-step')}[data-view="table"]`)).toContainText(
    'Login checks rows',
  );
});

test('the same time orders a markdown proof, then the note, then other proof', async ({
  relaunch,
}) => {
  const at = FIXED_NOW - 2 * HOUR;
  const { window: page } = await openPlan(relaunch, [
    proofsSnapshot([otherProof(at), ...proofs(at)]),
    notesSnapshot('T_alerts', at),
    markdownStep,
  ]);
  await openChain(page);
  await expect.poll(() => kinds(page)).toEqual(['proof', 'handover', 'proof']);
  await expect(page.locator(t('ade-proof-name')).first()).toHaveText('Login checks');
  await expect(page.locator(t('ade-proof-name')).last()).toHaveText('Perf checks');
});

test('contract: the markdown step draws inline', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(proofs()), markdownStep]);
  await openChain(page);
  await expandProof(page);
  const diagram = page.locator(`${t('ade-proof-markdown')} ${t('proof-diagram')}`);
  await expect(diagram).toHaveAttribute('data-diagram-type', 'flowchart');
  await expect(diagram.getByText('Check').first()).toBeVisible();
});

test('the markdown step draws at full height', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(proofs()), markdownStep]);
  await openChain(page);
  await expandProof(page);
  const body = page.locator(`${t('ade-proof-markdown')} ${t('proof-markdown')}`);
  // The drawn picture: the web's SVG states its role, GPUI marks its own.
  const picture = otherDriver(page) ? t('diagram-svg') : '[aria-roledescription]';
  const svg = body.locator(picture).first();
  await expect(svg).toBeVisible();
  const { height: scrollHeight, clientHeight } = await scroll(body).read();
  const fit = {
    clipped: scrollHeight > clientHeight + 1,
    svg: (await svg.boundingBox())?.height ?? 0,
    height: (await body.boundingBox())?.height ?? 0,
  };
  expect(fit.clipped).toBe(false);
  expect(fit.height).toBeGreaterThanOrEqual(fit.svg);
});

test('the markdown step does not hide its overflow', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(proofs()), markdownStep]);
  await openChain(page);
  await expandProof(page);
  const markdown = page.locator(t('ade-proof-markdown'));
  await expect(markdown).toBeVisible();
  const size = await scroll(markdown).read();
  expect([size.width - size.clientWidth, size.height - size.clientHeight]).toEqual([0, 0]);
});

test('summary and step text select', async ({ relaunch }) => {
  const long = 'A long step description that must wrap instead of ending in an ellipsis '.repeat(6);
  const list = proofs().map((p) => ({
    ...p,
    summary: 'Summary of the login checks',
    steps: p.steps.map((st) => (st.view === 'table' ? { ...st, description: long } : st)),
  }));
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(list), markdownStep]);
  await openChain(page);
  await expandProof(page);
  const entry = page.locator(t('ade-proof-entry'));
  const step = entry.locator(`${t('ade-proof-step')}[data-view="table"]`);
  const description = step.locator(`${part('proof-step-text')}`).first();
  for (const target of [entry.locator(`${part('proof-summary-text')}`), description]) {
    await target.click({ clickCount: 3 });
    const text = ((await target.textContent()) ?? '').trim();
    expect((await selectedText(page)).replaceAll('\n', '')).toContain(text);
  }
  const { width: scrollWidth, clientWidth } = await scroll(description).read();
  const wrap = {
    ellipsis: (await style(description, 'text-overflow')) === 'ellipsis',
    clipped: scrollWidth > clientWidth + 1,
  };
  expect(wrap).toEqual({ ellipsis: false, clipped: false });
});

test('the proof name opens the proof window of its task and folder', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    proofsSnapshot(proofs()),
    markdownStep,
  ]);
  await openChain(page);
  await expect(page.locator(t('ade-proof-open')).locator(t('ade-proof-name'))).toHaveText(
    'Login checks',
  );
  await page.locator(t('ade-proof-open')).click();
  await expect.poll(() => calls(control, IPC.proofOpenWindow)).toHaveLength(1);
  expect(calls(control, IPC.proofOpenWindow)[0]?.args).toEqual({
    taskId: 'T_alerts',
    slug: 'login-checks',
  });
});

test('a refused proof window toasts the error', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    proofsSnapshot(proofs()),
    markdownStep,
    {
      channel: IPC.proofOpenWindow,
      error: { code: 'E_INTERNAL', message: 'proof is gone' },
    },
  ]);
  await openChain(page);
  await page.locator(t('ade-proof-open')).click();
  await expect(page.locator('[data-sonner-toast]')).toContainText('proof is gone');
});

test('a proof starts collapsed: title and summary only', async ({ relaunch }) => {
  const list = proofs().map((p) => ({
    ...p,
    summary: 'Summary of the login checks',
  }));
  const { window: page, control } = await openPlan(relaunch, [proofsSnapshot(list), markdownStep]);
  await openChain(page);
  const entry = page.locator(t('ade-proof-entry'));
  await expect(entry.locator(t('ade-proof-name'))).toHaveText('Login checks');
  await expect(entry.getByRole('paragraph', { includeHidden: true })).toHaveText(
    'Summary of the login checks',
  );
  await expect(entry.locator(t('ade-proof-toggle'))).toHaveAttribute('aria-expanded', 'false');
  await expect(entry.locator(t('ade-proof-step'))).toHaveCount(0);
  await expect(entry.locator(t('ade-proof-markdown'))).toHaveCount(0);
  await expect(entry.locator(t('ade-proof-open'))).toHaveCount(1);
  expect(calls(control, IPC.proofStep)).toHaveLength(0);
});

test('an expanded proof stays expanded across a tab switch', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(proofs()), markdownStep]);
  await openChain(page);
  await expandProof(page);
  const entry = page.locator(t('ade-proof-entry'));
  await expect(entry.locator(t('ade-proof-step'))).toHaveCount(2);
  await page.locator(t('ade-panel-tab-main')).click();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(entry.locator(t('ade-proof-step'))).toHaveCount(2);
  await expect(entry.locator(t('ade-proof-toggle'))).toHaveAttribute('aria-expanded', 'true');
});

test('contract: a proof with image and data steps lists every step by its id', async ({
  relaunch,
}) => {
  const fx = contract<ProofFx[]>('proof-files', 'AdeTaskService.TaskProofs');
  const list = fx.map((p) => ({
    ...p,
    proofId: 'P_checkout',
    sessionId: '',
    closedAt: FIXED_NOW - HOUR,
    linkedAt: FIXED_NOW - HOUR,
    steps: p.steps.map((st, i) => ({ ...st, id: `s${i + 1}` })),
  }));
  const { window: page } = await openPlan(relaunch, [proofsSnapshot(list), markdownStep]);
  await openChain(page);
  await expandProof(page, 'checkout-fix');
  const entry = page.locator(t('ade-proof-entry'));
  await expect(entry.locator(t('ade-proof-path'))).toHaveText('proofs/checkout-fix');
  await expect(entry.locator(t('ade-proof-step'))).toHaveCount(3);
  await expect(entry.locator(`${t('ade-proof-step')}[data-view="image"]`)).toHaveCount(1);
});

test('Delete asks first, then removes the proof folder; no attach entry point exists', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    proofsSnapshot(proofs()),
    markdownStep,
    { channel: IPC.proofDelete },
  ]);
  await openChain(page);
  await expect(page.locator(t('ade-proof-attach'))).toHaveCount(0);
  await page.locator(t('ade-proof-remove')).click();
  await expect(page.locator(t('confirm-dialog-message'))).toContainText('Login checks');
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(control, IPC.proofDelete)).toHaveLength(1);
  expect(calls(control, IPC.proofDelete)[0]?.args).toEqual({
    sessionId: 'P_login',
  });
});

test('a proof changed push refetches the task proofs', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    proofsSnapshot(proofs()),
    markdownStep,
  ]);
  await openChain(page);
  await expect.poll(() => calls(control, IPC.adeTaskProofs).length).toBeGreaterThan(0);
  const before = calls(control, IPC.adeTaskProofs).length;
  await emitWailsEvent(page, IPC.proofChanged, { sessionId: 'P_login' });
  await expect
    .poll(() => calls(control, IPC.adeTaskProofs).length, { timeout: 15_000 })
    .toBeGreaterThan(before);
});

// Backend half: flows/proofflow TestProofFiles.
test('a new proof shows in the chain and no dialog opens', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [proofsSnapshot([]), markdownStep]);
  await openChain(page);
  await expect(page.locator(t('ade-proof-entry'))).toHaveCount(0);
  control.respond(IPC.adeTaskProofs, { proofs: proofs() });
  await emitWailsEvent(page, IPC.proofChanged, { sessionId: 'P_login' });
  await expect(page.locator(`${t('ade-proof-entry')}[data-slug="login-checks"]`)).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('an archived task shows its proof with no delete button', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx('H_1') },
    proofsSnapshot(proofs()),
    markdownStep,
  ]);
  await openArchivedActivity(page);
  await expect(page.locator(t('ade-proof-entry'))).toHaveCount(1);
  await expect(page.locator(t('ade-proof-remove'))).toHaveCount(0);
});
