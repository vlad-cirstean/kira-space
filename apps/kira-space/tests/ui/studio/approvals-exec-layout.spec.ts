import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';

// Contracts dbmcp-exec-cli, dbmcp-exec, ade-git-exec. Backend half: the cardOrder* flow checks pin the field
// order and notes, TestOutsideNotes and the dbmcp-exec-cli outsideShortFlag scenario pin Note.Arg. The exec card
// is one grid: every line starts at one value edge and each note sits on the line of its flag. Geometry and
// testids only, never note text.

const t = (id: string) => `[data-testid="${id}"]`;
const item = (file: string, key: string) => contract<ApprovalItem>(file, key);
const show = async (page: Page, file: string, key: string) => {
  await pushApprovals(page, [liveItem(item(file, key))]);
  await expect(page.locator(t('exec-approval-body'))).toBeVisible();
};
const left = async (page: Page, selector: string): Promise<number> => {
  const box = await page.locator(selector).first().boundingBox();
  if (!box) throw new Error(`no box for ${selector}`);
  return box.x;
};

type NoteGeometry = { gap: number; centreInside: boolean; line: string };
// Per note: where it sits against the value (or pill, or raw line) in front of it in the same flex line.
const noteGeometry = (page: Page): Promise<NoteGeometry[]> =>
  page.locator(t('exec-approval-field-note')).evaluateAll((notes) =>
    notes.map((note) => {
      const value = note.parentElement?.firstElementChild;
      if (!value) throw new Error('note without a value');
      const n = note.getBoundingClientRect();
      const v = value.getBoundingClientRect();
      const centre = n.top + Math.min(8, n.height / 2); // the note's first line
      return {
        gap: n.left - v.right,
        centreInside: centre > v.top && centre < v.bottom,
        line: value.textContent ?? '',
      };
    }),
  );

const SAME_LINE: { file: string; key: string; notes: number }[] = [
  { file: 'dbmcp-exec-cli', key: 'dockerRunMount', notes: 4 },
  { file: 'dbmcp-exec-cli', key: 'ghMerge', notes: 3 },
  { file: 'dbmcp-exec-cli', key: 'dockerRmForce', notes: 1 },
  { file: 'ade-git-exec', key: 'ApprovalsService.List#worktreeRemove', notes: 1 },
];

test('contract: a docker run card starts every line at one value edge', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  const edge = await left(page, `${t('exec-approval-field-action')} .font-data`);
  for (const sel of [
    t('exec-approval-field-command'),
    t('exec-approval-field-ports'),
    t('exec-approval-field-env'),
    `${t('exec-approval-field-mounts')} [data-shape="mount"]`,
    t('exec-approval-field-autoRemove'),
  ]) {
    expect(Math.abs((await left(page, sel)) - edge), sel).toBeLessThanOrEqual(1);
  }
});

for (const c of SAME_LINE) {
  test(`contract: ${c.key} shows each note on its flag's line`, async ({ relaunch }) => {
    const { window: page } = await relaunch({});
    await show(page, c.file, c.key);
    const geo = await noteGeometry(page);
    expect(geo).toHaveLength(c.notes);
    for (const g of geo) {
      expect(g.centreInside, g.line).toBe(true);
      expect(g.gap, g.line).toBeGreaterThanOrEqual(-1);
      expect(g.gap, g.line).toBeLessThan(16);
    }
  });
}

test('contract: the rw mount note is on the cache line', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  const mounts = page.locator(t('exec-approval-field-mounts'));
  await expect(mounts.locator(t('exec-approval-field-note'))).toHaveCount(1);
  const line = mounts.locator('div:has(> [data-shape="mount"]):has(> [data-testid$="field-note"])');
  await expect(line).toHaveCount(1);
  await expect(line).toContainText('cache');
});

test('contract: captions show only where the value is ambiguous', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  const captions = page.locator(t('exec-approval-caption'));
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  await expect(captions).toHaveCount(0);
  await show(page, 'dbmcp-exec', 'scale');
  await expect(captions).toHaveText(['Namespace', 'Replicas']);
  await show(page, 'dbmcp-exec', 'cardOrderKubectlGet');
  await expect(captions).toHaveText(['Selector', 'Output']);
  // The row and pill labels stay for assistive tech.
  await expect(page.locator(`${t('exec-approval-fields')} dt`)).toHaveText([
    'Selector',
    'Scope',
    'Output',
    'Display',
  ]);
});

test('contract: the icon of a self-evident field names it in a tooltip', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  await page.locator('dt', { hasText: 'Ports' }).locator('.codicon').hover();
  await expect(page.getByRole('tooltip').first()).toHaveText('Ports');
});

test('contract: below the container width a note is a popover trigger at the end of its line', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await page.setViewportSize({ width: 560, height: 900 });
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  const notes = page.locator(t('exec-approval-field-note'));
  const triggers = page.locator(t('exec-approval-note-trigger'));
  await expect(notes).toHaveCount(4);
  for (const n of await notes.all()) await expect(n).toBeHidden();
  await expect(triggers).toHaveCount(4);
  const text = (await notes.first().textContent())?.trim() ?? '';
  expect(text).not.toBe('');
  // Click opens the popover with the same text; Escape closes it.
  await triggers.first().click();
  const popover = page.locator(t('exec-approval-note-popover'));
  await expect(popover).toHaveText(text);
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  // The keyboard opens it too.
  await triggers.nth(1).focus();
  await page.keyboard.press('Enter');
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
});

test('contract: an outside kubectl note sits on the raw line holding its flag', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec', 'outsideNotes');
  await expect(page.locator(t('exec-approval-notes'))).toHaveCount(0);
  const geo = await noteGeometry(page);
  expect(geo.map((g) => g.line.trim())).toEqual(['--grace-period=0 \\', '--force \\']);
  for (const g of geo) expect(g.centreInside).toBe(true);
});

test('contract: a note on a short flag sits on the line of the flag as written', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec-cli', 'outsideShortFlag');
  const geo = await noteGeometry(page);
  expect(geo.map((g) => g.line.trim())).toEqual(['-f \\', '--privileged web']);
  await expect(page.locator(t('exec-approval-notes'))).toHaveCount(0);
});

test('contract: notes that name no flag token fall back to the Flag notes row', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  const it = item('dbmcp-exec', 'outsideNotes');
  const payload = it.payload as { notes: { arg?: string }[] };
  const bare = {
    ...it,
    payload: { ...payload, notes: payload.notes.map(({ arg: _, ...n }) => n) },
  };
  await pushApprovals(page, [liveItem(bare as ApprovalItem)]);
  await expect(page.locator(t('exec-approval-field-note'))).toHaveCount(0);
  const row = page.locator(t('exec-approval-notes'));
  await expect(row).toBeVisible();
  await expect(row.locator('p')).toHaveCount(payload.notes.length);
});

test('contract: the header names the curl host once and a CLI keeps tool and server', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  const curl = item('dbmcp-exec', 'curlWrite');
  await pushApprovals(page, [liveItem(curl)]);
  const name = (await page.locator(t('approval-target-name')).textContent())?.trim() ?? '';
  expect(name).not.toBe('');
  const parts = await page.locator(t('approval-target-part')).allTextContents();
  expect(parts.map((p) => p.trim())).not.toContain(name);
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  await expect(page.locator(`${t('approval-target-part')}[data-part="tool"]`)).toHaveCount(1);
  await expect(page.locator(`${t('approval-target-part')}[data-part="server"]`)).toHaveCount(1);
});

test('contract: the raw command toggle is sentence case at the value edge', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await show(page, 'dbmcp-exec-cli', 'dockerRunMount');
  const toggle = page.locator(t('exec-approval-raw-toggle'));
  await expect(toggle).toHaveText('Raw command');
  await expect(toggle).toHaveCSS('text-transform', 'none');
  const edge = await left(page, t('exec-approval-field-command'));
  const box = await toggle.boundingBox();
  expect(Math.abs((box?.x ?? 0) - edge)).toBeLessThanOrEqual(1);
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
});
