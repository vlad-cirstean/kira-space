import {
  expect,
  part,
  scroll,
  selectedText,
  test,
  type UiLocator,
  type UiPage,
  webEval,
} from './fixtures';
import { installClipboardSpy, lastClipboardWrite } from './studio/support/clipboard';
import {
  adeFixture,
  archivedTaskFx,
  openArchivedActivity,
  openPlan,
  openTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Unified notes: user notes and agent handovers in one chain. Contract ade-notes; backend half
// adeflow TestUnifiedNotes.

interface ChainFx {
  id: string;
  taskId: string;
  body: string;
  source: string;
  state: string;
}

function chain(taskId: string): ChainFx[] {
  const fx = contract<{ handovers: ChainFx[] }>('ade-notes', 'AdeTaskService.Handovers#chain');
  return fx.handovers.map((h, i) => ({ ...h, id: `h_${i}`, taskId }));
}

function chainSnapshot(taskId: string): ControlSnapshot {
  return { channel: IPC.adeTaskHandovers, response: { handovers: chain(taskId) } };
}

async function openActivity(page: UiPage, taskId = 'T_alerts'): Promise<void> {
  await openTask(page, taskId);
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-task-chain'))).toBeVisible();
}

/** The task chain with the newest note's body replaced, and the browser opener mocked. */
async function openUserNote(relaunch: Parameters<typeof openPlan>[0], body: string) {
  const [first, ...rest] = chain('T_alerts');
  const opened = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskHandovers,
      response: { handovers: [{ ...first, source: 'user', body }, ...rest] },
    },
    { channel: IPC.linkOpenExternal, response: null },
  ]);
  await openActivity(opened.window);
  return opened;
}

/** Selects the note's first block and records what each copy takes. */
const selectFirstBlock = (body: UiLocator) =>
  webEval(body, (el) => {
    const w = window as unknown as { __selectionCopied: string[] };
    w.__selectionCopied = [];
    document.addEventListener('copy', () => w.__selectionCopied.push(String(getSelection())));
    const first = el.querySelector('p, li, h1, h2, div') ?? el;
    const range = document.createRange();
    range.selectNodeContents(first);
    getSelection()?.removeAllRanges();
    getSelection()?.addRange(range);
  });

const selectionCopies = (page: UiPage) =>
  webEval(page, () => (window as unknown as { __selectionCopied: string[] }).__selectionCopied);

test('contract: the chain lists notes and the agent handover newest first, marked by author', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  const entries = page.locator(`${t('ade-task-chain')} [data-author]`);
  await expect(entries).toHaveCount(4);
  expect(
    await Promise.all((await entries.all()).map((e) => e.getAttribute('data-author'))),
  ).toEqual(['user', 'agent', 'user', 'user']);
  await expect(entries.first()).toContainText('Ship on Friday.');
  await expect(entries.nth(1)).toContainText('Form wired.');
  await expect(entries.nth(2).getByRole('strong')).toHaveText('new');
  await expect(entries.nth(2).locator(t('ade-note-stage'))).toHaveCount(0);
  await expect(page.locator(t('ade-note-composer'))).toHaveCount(0);
  await expect(page.locator(t('ade-notes-toolbar-btn'))).toHaveCount(0);
});

test("contract: only the user's own notes offer Edit; the agent's row is read-only", async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  const entries = page.locator(`${t('ade-task-chain')} [data-author]`);
  await expect(entries).toHaveCount(4);
  await expect(entries.locator(t('ade-handover-edit'))).toHaveCount(3);
  await expect(entries.nth(1)).toHaveAttribute('data-author', 'agent');
  await expect(entries.nth(1).locator(t('ade-handover-edit'))).toHaveCount(0);
  await expect(entries.nth(0).locator(t('ade-handover-edit'))).toHaveCount(1);
});

test('Add note reveals the composer; Mod+Enter sends AddNote with Markdown and hides it', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    chainSnapshot('T_alerts'),
    { channel: IPC.adeTaskAddNote, response: chain('T_alerts')[0] },
  ]);
  await openActivity(page);
  await page.locator(t('ade-note-add')).click();
  await expect(page.locator(t('ade-note-composer'))).toBeVisible();
  await expect(page.locator(t('ade-notes-toolbar-btn')).first()).toBeVisible();
  await page.locator(`${t('ade-note-composer')} ${part('rich-editor')}`).click();
  await page.keyboard.type('Check **digest**');
  await page.keyboard.press('Meta+Enter');
  await expect.poll(() => calls(control, IPC.adeTaskAddNote)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddNote)[0]?.args).toEqual({
    taskId: 'T_alerts',
    body: 'Check **digest**',
  });
  await expect(page.locator(t('ade-note-composer'))).toHaveCount(0);
});

test('the composer draft survives a switch to the Sessions tab and back', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  await page.locator(t('ade-note-add')).click();
  await page.locator(`${t('ade-note-composer')} ${part('rich-editor')}`).click();
  await page.keyboard.type('half a thought');
  await page.locator(t('ade-panel-tab-sessions')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(`${t('ade-note-composer')} ${part('rich-editor')}`)).toHaveText(
    'half a thought',
  );
});

test("editing the user's own note uses the same editor and sends UpdateHandover", async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  const row = page.locator(`${t('ade-task-chain')} ${t('ade-note-row')}`).first();
  await row.locator(t('ade-handover-edit')).click();
  await expect(page.locator(t('ade-notes-toolbar-btn')).first()).toBeVisible();
  await row.locator(part('rich-editor')).fill('Corrected handover.');
  await row.locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateHandover)[0]?.args).toEqual({
    id: 'h_0',
    body: 'Corrected handover.',
    updatedAt: expect.any(Number),
  });
});

test('a save refused for a changed row keeps the text and the next save resends', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    chainSnapshot('T_alerts'),
    { channel: IPC.adeTaskUpdateHandover, error: { code: 'conflict', message: 'entry changed' } },
  ]);
  await openActivity(page);
  const row = page.locator(`${t('ade-task-chain')} ${t('ade-note-row')}`).first();
  await row.locator(t('ade-handover-edit')).click();
  await row.locator(part('rich-editor')).fill('Corrected handover.');
  await row.locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(1);
  await expect(row.locator(t('ade-handover-error'))).toBeVisible();
  await expect(row.locator(part('rich-editor'))).toHaveText('Corrected handover.');
  await row.locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(2);
});

test('an archived task shows the chain read-only: no Add, no editor controls', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx('H_1') },
    chainSnapshot('H_1'),
  ]);
  await openArchivedActivity(page);
  await expect(page.locator(`${t('ade-task-chain')} [data-author]`)).toHaveCount(4);
  await expect(page.locator(t('ade-note-add'))).toHaveCount(0);
  await expect(page.locator(t('ade-handover-edit'))).toHaveCount(0);
  await expect(page.locator(t('ade-notes-toolbar-btn'))).toHaveCount(0);
  await expect(
    page.locator(`${t('ade-task-chain')} ${t('ade-handover-body')}`).first(),
  ).toBeVisible();
  await expect(page.locator(`${t('ade-task-chain')} [contenteditable]`)).toHaveCount(0);
});

test('the Add popover notes field is the rich editor and CreateTask carries its Markdown', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCreateTask, response: { ...adeFixture<object>('task'), id: 'T_deps' } },
  ]);
  await page.locator(t('ade-add')).click();
  await page.locator(t('ade-nw-title')).fill('Export CSV');
  await expect(
    page.locator(`${t('ade-nw-notes')} ${t('ade-notes-toolbar-btn')}`).first(),
  ).toBeVisible();
  await page.locator(`${t('ade-nw-notes')} ${part('rich-editor')}`).click();
  await page.keyboard.type('Mind the **header** row');
  await page.locator(t('ade-nw-add')).click();
  await expect.poll(() => calls(control, IPC.adeTaskCreateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCreateTask)[0]?.args).toMatchObject({
    title: 'Export CSV',
    notes: 'Mind the **header** row',
  });
});

test('a read-only body renders its Markdown statically and links open only with the modifier', async ({
  relaunch,
}) => {
  const body = [
    '# Plan',
    '',
    '- first',
    '- second',
    '',
    '- [ ] open item',
    '- [x] done item',
    '',
    'line one',
    'line two [site](https://example.com/a) [bad](javascript:alert(1))',
  ].join('\n');
  const { window: page, control } = await openUserNote(relaunch, body);
  const view = page.locator(`${t('ade-task-chain')} ${t('ade-handover-body')}`).first();
  await expect(view.getByRole('heading', { level: 1, includeHidden: true })).toHaveText('Plan');
  const items = view.getByRole('listitem', { includeHidden: true });
  const checkbox = page.getByRole('checkbox', { includeHidden: true });
  await expect(items.filter({ hasNot: checkbox })).toHaveCount(2);
  const boxes = view.getByRole('checkbox', { includeHidden: true });
  await expect(boxes).toHaveCount(2);
  await expect(boxes.first()).toBeDisabled();
  await expect(view.locator('[contenteditable]')).toHaveCount(0);
  const link = view.getByRole('link').filter({ hasText: 'site' });
  await link.click();
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
  await link.click({ modifiers: ['Meta'] });
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: 'https://example.com/a' });
  const bad = view.getByText('bad', { exact: true });
  expect(await bad.getAttribute('href')).toBeFalsy();
});

test('a note link opens in the browser on a modifier click only', async ({ relaunch }) => {
  const { window: page, control } = await openUserNote(
    relaunch,
    'See [site](https://example.com/a) first.',
  );
  const link = page
    .locator(`${t('ade-task-chain')} ${t('ade-handover-body')}`)
    .first()
    .getByRole('link');
  await link.click();
  await link.click({ modifiers: ['Meta'] });
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: 'https://example.com/a' });
});

test('contract: Copy puts the stored note on the clipboard byte for byte; a selection copies only itself', async ({
  relaunch,
}) => {
  const note = contract<ChainFx & Record<string, unknown>>(
    'ade-notes',
    'AdeTaskService.AddNote#large',
  );
  expect(note.body.length).toBeGreaterThan(5000);
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskHandovers,
      response: { handovers: [{ ...note, id: 'h_big', taskId: 'T_alerts' }] },
    },
  ]);
  await openActivity(page);
  await installClipboardSpy(page);
  await page.locator(t('ade-handover-copy')).click();
  await expect.poll(() => lastClipboardWrite(page)).toBe(note.body);

  const body = page.locator(`${t('ade-task-chain')} ${t('ade-handover-body')}`).first();
  await selectFirstBlock(body);
  const selected = await selectedText(page);
  expect(selected.length).toBeGreaterThan(0);
  expect(selected.length).toBeLessThan(note.body.length);
  await page.keyboard.press('ControlOrMeta+C');
  await expect.poll(() => selectionCopies(page)).toEqual([selected]);
});

test('contract: a long note shows its first lines; Show more expands it and the choice survives a tab switch', async ({
  relaunch,
}) => {
  const note = contract<ChainFx & Record<string, unknown>>(
    'ade-notes',
    'AdeTaskService.AddNote#large',
  );
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskHandovers,
      response: { handovers: [{ ...note, id: 'h_big', taskId: 'T_alerts' }] },
    },
  ]);
  await openActivity(page);
  const more = page.locator(t('ade-handover-more'));
  const box = page.locator(`${t('ade-handover-clamp')} [data-slot="clamped-content-box"]`);
  await expect(more).toHaveText('Show more');
  await expect(more).toHaveAttribute('aria-expanded', 'false');
  const sizes = async () => {
    const { clientHeight, height } = await scroll(box).read();
    return { h: clientHeight, s: height };
  };
  const clamped = await sizes();
  expect(clamped.h).toBeLessThan(200);
  expect(clamped.s).toBeGreaterThan(clamped.h);
  await more.click();
  await expect(more).toHaveText('Show less');
  await expect(more).toHaveAttribute('aria-expanded', 'true');
  const open = await sizes();
  expect(open.s).toBeLessThanOrEqual(open.h + 1);
  await page.locator(t('ade-panel-tab-main')).click();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(more).toHaveText('Show less');
  await more.click();
  await expect(more).toHaveText('Show more');
});

test('a note entry is padded 6px', { tag: '@web' }, async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  const first = page.locator(`${t('ade-task-chain')} [data-kind="handover"]`).first();
  await expect(first).toHaveCSS('padding-top', '6px');
});

test('contract: short notes show in full with no Show more; entries sit close', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [chainSnapshot('T_alerts')]);
  await openActivity(page);
  await expect(page.locator(t('ade-handover-more'))).toHaveCount(0);
  const cards = page.locator(`${t('ade-task-chain')} [data-kind="handover"]`);
  const first = cards.first();
  const left = async (el: UiLocator) => (await el.boundingBox())?.x ?? Number.NaN;
  const header = first.locator(':scope > :first-child');
  const body = first.locator(t('ade-handover-body'));
  const geometry = {
    headerInset: (await left(header)) - (await left(first)),
    bodyInset: (await left(body)) - (await left(first)),
  };
  expect(Math.abs(geometry.bodyInset - geometry.headerInset)).toBeLessThanOrEqual(1);
  const boxes = await Promise.all(
    (await cards.all()).map(async (e) => {
      const r = await e.boundingBox();
      return { top: r?.y ?? 0, bottom: r ? r.y + r.height : 0 };
    }),
  );
  for (let i = 1; i < boxes.length; i++) {
    const gap = (boxes[i]?.top ?? 0) - (boxes[i - 1]?.bottom ?? 0);
    expect(gap).toBeLessThanOrEqual(4);
  }
});
