import { editorWithin } from '@workbench/testing/ui/codeEditor';
import { expect, filesTest, part, test, type UiLocator, type UiPage, webEval } from './fixtures';
import { contract } from './support/contract';
import { installGitStreamMock } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import { stubClipboard } from './support/logSpecs';
import { emitWailsEvent } from './support/mockRuntime';
import { repoRowById, repoTab } from './support/repoRows';
import type { ControlSnapshot } from './support/types';

// Same scenario as windowflow TestTerminalFileLinks; the UI harness's macOS user agent makes Meta
// the primary modifier.

const REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

const SCENARIO = 'terminal-file-links';
const resolveArgs = contract<{ paths: string[] }>(
  SCENARIO,
  'args:OpenedFilesService.TerminalResolve',
);
const resolved = contract<{ paths: string[] }>(SCENARIO, 'OpenedFilesService.TerminalResolve');
const openArgs = contract<{ path: string; line: number; col: number }>(
  SCENARIO,
  'args:OpenedFilesService.TerminalOpen',
);
const notOpenable = JSON.parse(
  contract<string>(SCENARIO, 'error:OpenedFilesService.TerminalOpen'),
) as { code: string; message: string };
const pendingTerminal = contract<Array<Record<string, unknown>>>(
  SCENARIO,
  'OpenedFilesService.Pending:terminal',
);
const { url } = contract<{ url: string }>('terminal-link', 'args:LinkService.OpenExternal');

const PATHS = resolveArgs.paths;
const CANDIDATES = PATHS.filter((p) => p !== 'src');
const LINE = `${PATHS[0]}:${openArgs.line}:${openArgs.col} ${PATHS.slice(1).join(' ')}`;

const BASE: ControlSnapshot[] = [
  { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  { channel: IPC.linkOpenExternal, response: null },
  { channel: IPC.openedFilesTerminalResolve, response: resolved },
  { channel: IPC.openedFilesTerminalOpen, response: null },
];

async function printLine(page: UiPage, line: string): Promise<string> {
  await installGitStreamMock(page, REPO.repoId);
  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="tab-strip-new"]').click();
  await expect(page.locator(part('terminal-rows'))).toBeVisible();
  const terminalId = await page
    .locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id');
  expect(terminalId).not.toBeNull();
  await emitWailsEvent(page, IPC.terminal, {
    terminalId,
    data: Buffer.from(`${line}\r\n`).toString('base64'),
    end: Buffer.byteLength(`${line}\r\n`),
    exited: false,
  });
  return terminalId ?? '';
}

/** Pointer position, inside `row`, over the middle of the first occurrence of `needle`. A terminal
 * is a monospace grid, so the column gives it. */
async function over(
  row: UiLocator,
  needle: string,
  control: { log(): { channel: string; args?: unknown }[] },
): Promise<{ x: number; y: number }> {
  const text = (await row.textContent()) ?? '';
  const col = text.indexOf(needle) + Math.floor(needle.length / 2);
  if (!text.includes(needle)) throw new Error(`${needle} not on the row`);
  const sized = control
    .log()
    .filter((e) => e.channel === IPC.terminalResize || e.channel === IPC.terminalOpen);
  const { cols } = (sized[sized.length - 1] as { args: unknown }).args as { cols: number };
  const box = await row.boundingBox();
  if (!box) throw new Error('the row has no box');
  return { x: ((col + 0.5) * box.width) / cols, y: box.height / 2 };
}

const calls = (control: { log(): { channel: string; args?: unknown }[] }, channel: string) =>
  control.log().filter((e) => e.channel === channel);
const hint = (page: UiPage) => page.locator('[data-testid="terminal-link-hint"]');

test('contract: a file path opens in Kira Space only on Cmd/Ctrl-click, with a hover hint', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: BASE });
  const terminalId = await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();
  const at = await over(row, `${PATHS[0]}:${openArgs.line}`, control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await expect(hint(page)).toContainText(`${PATHS[0]}:${openArgs.line}:${openArgs.col}`);
  await expect(hint(page)).toContainText('-click to open');
  const asked = calls(control, IPC.openedFilesTerminalResolve);
  expect(asked[0]?.args).toMatchObject({ terminalId, paths: CANDIDATES });

  await row.click({ position: at, force: true });
  expect(calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(0);
  await row.click({ position: at, modifiers: ['Meta'], force: true });
  await expect.poll(() => calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.openedFilesTerminalOpen)[0]?.args).toMatchObject({
    terminalId,
    path: PATHS[0],
    line: openArgs.line,
    col: openArgs.col,
  });
});

const menu = (page: UiPage) => page.locator('[data-testid="context-menu"]');

test('contract: right-click on a file path offers Open and Copy path, opening nothing itself', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();
  const at = await over(row, `${PATHS[0]}:${openArgs.line}`, control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: at, button: 'right', force: true });
  await expect(menu(page)).toBeVisible();
  await expect(page.locator('[data-testid="menu-item-open-file"]')).toBeVisible();
  await expect(page.locator('[data-testid="menu-item-copy-path"]')).toBeVisible();
  expect(calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(0);
});

test('contract: Copy path copies the absolute resolved path', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();
  const clipboard = await stubClipboard(page);
  const at = await over(row, `${PATHS[0]}:${openArgs.line}`, control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: at, button: 'right', force: true });
  await page.locator('[data-testid="menu-item-copy-path"]').click();
  await expect.poll(clipboard).toEqual([resolved.paths[0]]);
  await expect(menu(page)).toBeHidden();
});

test('contract: Open from the menu opens the path at its line and column', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  const terminalId = await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();
  const at = await over(row, `${PATHS[0]}:${openArgs.line}`, control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: at, button: 'right', force: true });
  await page.locator('[data-testid="menu-item-open-file"]').click();
  await expect.poll(() => calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.openedFilesTerminalOpen)[0]?.args).toMatchObject({
    terminalId,
    path: PATHS[0],
    line: openArgs.line,
    col: openArgs.col,
  });
});

test('contract: right-click away from a link shows no menu; Cmd+right-click opens nothing', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();

  await page
    .locator(part('terminal-rows'))
    .click({ position: { x: 300, y: 200 }, button: 'right', force: true });
  await expect(menu(page)).toBeHidden();

  const at = await over(row, `${PATHS[0]}:${openArgs.line}`, control);
  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: at, button: 'right', modifiers: ['Meta'], force: true });
  expect(calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(0);
});

test('contract: a path soft-wrapped over several rows is one link', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  const long = `wrapped/${'dir/'.repeat(150)}last.go`;
  await printLine(page, long);
  const row = page.locator(part('terminal-row'), { hasText: 'last.go' });
  await expect(row).toBeVisible();
  const clipboard = await stubClipboard(page);
  const at = await over(row, 'last.go', control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  expect(
    calls(control, IPC.openedFilesTerminalResolve).some((e) =>
      JSON.stringify(e.args).includes(long),
    ),
  ).toBe(true);
  await row.click({ position: at, button: 'right', force: true });
  await page.locator('[data-testid="menu-item-copy-path"]').click();
  await expect.poll(clipboard).toEqual([resolved.paths[0]]);

  const next = { x: at.x + 8, y: at.y };
  await row.hover({ position: next, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: next, modifiers: ['Meta'], force: true });
  await expect.poll(() => calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.openedFilesTerminalOpen)[0]?.args).toMatchObject({ path: long });
});

test('contract: a quoted path with a space links and opens', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, 'edited "My Docs/a.ts" today');
  const row = page.locator(part('terminal-row'), { hasText: 'My Docs/a.ts' });
  await expect(row).toBeVisible();
  const at = await over(row, 'My Docs/a.ts', control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await expect(hint(page)).toContainText('My Docs/a.ts');
  await row.click({ position: at, modifiers: ['Meta'], force: true });
  await expect.poll(() => calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.openedFilesTerminalOpen)[0]?.args).toMatchObject({
    path: 'My Docs/a.ts',
  });
});

test('contract: a path that is not a file is not a link', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();

  for (const name of ['missing.go', ' src ']) {
    const at = await over(row, name, control);
    await row.hover({ position: at, force: true });
    await expect
      .poll(() => calls(control, IPC.openedFilesTerminalResolve).length)
      .toBeGreaterThan(0);
    await expect(hint(page)).toBeHidden();
    await row.click({ position: at, modifiers: ['Meta'], force: true });
  }
  expect(calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(0);
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
});

test('contract: a web link on the same line still opens in the browser', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: BASE });
  await printLine(page, `${url} ${PATHS[0]}`);
  const row = page.locator(part('terminal-row'), { hasText: url });
  await expect(row).toBeVisible();
  const at = await over(row, url, control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toContainText(url);
  await row.click({ position: at, modifiers: ['Meta'], force: true });
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(0);
  for (const e of calls(control, IPC.openedFilesTerminalResolve)) {
    expect(JSON.stringify(e.args)).not.toContain('example.com');
  }
});

test('contract: a file gone by click time announces the error', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [
      ...BASE.filter((s) => s.channel !== IPC.openedFilesTerminalOpen),
      { channel: IPC.openedFilesTerminalOpen, error: notOpenable },
    ],
  });
  await printLine(page, LINE);
  const row = page.locator(part('terminal-row'), { hasText: PATHS[0] });
  await expect(row).toBeVisible();
  const at = await over(row, PATHS[0] ?? '', control);

  await row.hover({ position: at, force: true });
  await expect(hint(page)).toBeVisible();
  await row.click({ position: at, modifiers: ['Meta'], force: true });
  await expect.poll(() => calls(control, IPC.openedFilesTerminalOpen)).toHaveLength(1);
  await expect(page.locator('[data-testid="app-live-region"]')).toContainText(notOpenable.message);
});

filesTest('contract: the opened window places the cursor', async ({ relaunch }) => {
  const target = pendingTerminal[0];
  if (!target) throw new Error('contract has no pending target');
  const { line, col } = target as { line: number; col: number };
  const text = 'package a\nfunc a() {}\nvar x = 1\n';
  const { window: page, control } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      {
        channel: IPC.codeWorkspaceReadFile,
        args: { id: REPO.id, path: target.relPath },
        response: {
          kind: 'found',
          text,
          bytes: text.length,
          limitBytes: 8 * 1024 * 1024,
          language: 'go',
        },
      },
      { channel: IPC.openedFilesIsFilesWindow, response: true },
      { channel: IPC.openedFilesPending, response: [{ ...target, repoId: REPO.id }] },
    ],
  });
  await expect(repoTab(page, 'repo-file')).toHaveAttribute('data-active', 'true');
  const lines = page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`);
  await expect(lines).toContainText('func a() {}');
  await expect
    .poll(() => cursorAt(page, '[data-testid="repo-file-editor"]'))
    .toEqual({ line, col });
  await expect
    .poll(() =>
      calls(control, IPC.tabsSave).some((e) =>
        JSON.stringify(e.args).includes(`"revealLine":${line}`),
      ),
    )
    .toBe(true);
});

filesTest('contract: a local file opens at its line', async ({ relaunch }) => {
  const outside = { path: '/tmp/work/notes/b.json', repoId: '', relPath: '', line: 2 };
  const text = '{\n  "k": 1\n}\n';
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.openedFilesIsFilesWindow, response: true },
      { channel: IPC.openedFilesPending, response: [outside] },
      {
        channel: IPC.openedFilesRead,
        args: { path: outside.path },
        response: {
          kind: 'found',
          text,
          bytes: text.length,
          limitBytes: 8 * 1024 * 1024,
          language: 'json',
          stat: { hash: 'f'.repeat(64), size: text.length },
        },
      },
    ],
  });
  await expect(
    page.locator(`[data-testid="local-file-editor"] ${part('editor-lines')}`),
  ).toContainText('"k": 1');
  await expect
    .poll(() => cursorAt(page, '[data-testid="local-file-editor"]'))
    .toMatchObject({ line: outside.line });
});

/** The cursor's 1-based line and column: the GPUI editor root says it, Monaco only draws it. */
async function cursorAt(
  page: UiPage,
  editor: string,
): Promise<{ line: number; col: number } | null> {
  const root = editorWithin(page.locator(editor)).first();
  const said = await root.getAttribute('data-kira-cursor');
  if (said) {
    const [line = 0, col = 0] = said.split(':').map(Number);
    return { line, col };
  }
  return webEval(page.locator(editor), (el) => {
    const cursor = el.querySelector('.cursor')?.getBoundingClientRect();
    const rows = [...el.querySelectorAll('.view-lines .view-line')].map((r) => ({
      r: r.getBoundingClientRect(),
      text: r.textContent ?? '',
    }));
    if (!cursor || rows.length === 0) return null;
    rows.sort((a, b) => a.r.top - b.r.top);
    const idx = rows.findIndex((row) => cursor.top + cursor.height / 2 < row.r.bottom);
    const row = rows[idx];
    const widest = rows.reduce((a, b) => (b.text.length > a.text.length ? b : a));
    if (!row || !widest.text.length) return null;
    const span = el.querySelector('.view-line span span, .view-line span');
    const charWidth = (span?.getBoundingClientRect().width ?? 0) / (span?.textContent?.length || 1);
    return {
      line: idx + 1,
      col: Math.round((cursor.left - row.r.left) / (charWidth || 1)) + 1,
    };
  });
}
