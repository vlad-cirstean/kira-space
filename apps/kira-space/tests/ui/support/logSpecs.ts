import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { clipboard, otherDriver, scroll, selectedText } from '@workbench/testing/ui/driver/web';
import { clipboardWrites, recordClipboard, webEval } from '@workbench/testing/ui/webOnly';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { IPC } from './ipcChannels';

/** `n` stdout chunks, the first ANSI-green: ~18 px each, far above the default viewport. */
export const longLog = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    seq: i + 1,
    stream: 'stdout',
    text: `${i === 0 ? '\u001b[32mfirst\u001b[0m' : `line ${i + 1}`} of the log\n`,
  }));

/** Drags from one log line to the next and returns what a copy would take: the page selection on
 * web, the picked rows copied on GPUI. */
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
  if (!otherDriver(page)) return selectedText(page);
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
  if (otherDriver(log.page())) return (await scroll(log).read()).height;
  return (await scroll(log.locator(':scope > *').last()).read()).clientHeight;
}

/** Picks the rows from `first` to `last` and returns what a copy takes. GPUI drags over them; the
 * web sets the range and records the copy handler's text, since WebKit refuses an ungestured
 * clipboard read. */
export async function copyRows(
  page: UiPage,
  rows: UiLocator,
  first: number,
  last: number,
): Promise<string> {
  if (otherDriver(page)) {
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
  const testid = await rows.first().getAttribute('data-testid');
  await webEval(
    page,
    ([id, from, to]) => {
      const els = document.querySelectorAll(`[data-testid="${id}"]`);
      const range = document.createRange();
      range.setStartBefore(els[from as number] as Element);
      range.setEndAfter(els[to as number] as Element);
      const sel = window.getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
      const w = window as unknown as { __copied: string[] };
      w.__copied = [];
      const orig = DataTransfer.prototype.setData;
      DataTransfer.prototype.setData = function (format: string, data: string) {
        if (format === 'text/plain') w.__copied.push(data);
        return orig.call(this, format, data);
      };
    },
    [testid, first, last] as const,
  );
  await page.keyboard.press('ControlOrMeta+C');
  const copied = () => webEval(page, () => (window as unknown as { __copied: string[] }).__copied);
  await expect.poll(async () => (await copied()).length).toBe(1);
  return (await copied())[0] ?? '';
}
