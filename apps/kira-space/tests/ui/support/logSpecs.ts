import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { clipboardWrites, recordClipboard } from '@workbench/testing/ui/driver/helpers';
import { clipboard, scroll } from '@workbench/testing/ui/driver/ops';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { IPC } from './ipcChannels';

/** `n` stdout chunks, the first ANSI-green: ~18 px each, far above the default viewport. */
export const longLog = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    seq: i + 1,
    stream: 'stdout',
    text: `${i === 0 ? '\u001b[32mfirst\u001b[0m' : `line ${i + 1}`} of the log\n`,
  }));

/** Drags from one log line to the next and returns what a copy takes: the picked rows. */
export async function dragSelect(page: UiPage, rows: UiLocator): Promise<string> {
  const first = rows.and(page.locator('[data-index="1"]'));
  const second = rows.and(page.locator('[data-index="2"]'));
  await first.waitFor();
  await second.waitFor();
  const a = (await first.boundingBox())!;
  const b = (await second.boundingBox())!;
  await page.mouse.move(a.x + 2, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width - 2, b.y + b.height / 2, { steps: 5 });
  await page.mouse.up();

  await page.keyboard.press('ControlOrMeta+C');
  return clipboard.read(page);
}

/** The `longLog(n)` text as Copy log writes it: ANSI stripped, one line each. */
export const longLogText = (n: number) =>
  ['first of the log', ...Array.from({ length: n - 1 }, (_, i) => `line ${i + 2} of the log`)].join(
    '\n',
  );

/** Records clipboard writes; the reader returns every one. */
export async function stubClipboard(page: UiPage): Promise<() => Promise<string[]>> {
  await recordClipboard(page);
  return () => clipboardWrites(page);
}

/** Opens `run`'s log tab from the Operations panel with `chunks` as its log. */
export async function openRunLog(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  script: unknown,
  run: unknown & { id: string },
  chunks: unknown,
): Promise<{ page: UiPage; log: UiLocator }> {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [script] } },
      { channel: IPC.scriptRunsList, response: [run] },
      { channel: IPC.scriptRunsReadLog, response: { chunks, truncated: false } },
    ],
  });
  await page.locator('[data-testid="toggle-operations-panel"]').click();
  await page.locator(`[data-op-id="run:${run.id}"]`).click({ button: 'right' });
  await page.locator('[data-testid="menu-item-open-run"]').click();
  return { page, log: page.locator('[data-testid="script-run-view"] [data-testid="run-log"]') };
}

/** The height of all the lines a virtualized log holds, drawn or not. */
export async function logContentHeight(log: UiLocator): Promise<number> {
  return (await scroll(log).read()).height;
}

/** Drags over the rows from `first` to `last` and returns what a copy takes. */
export async function copyRows(
  page: UiPage,
  rows: UiLocator,
  first: number,
  last: number,
): Promise<string> {
  const a = (await rows.nth(first).boundingBox())!;
  const b = (await rows.nth(last).boundingBox())!;
  // From the middle: the panel splitter's hit area lies over a row's left edge.
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.press('ControlOrMeta+C');
  return clipboard.read(page);
}
