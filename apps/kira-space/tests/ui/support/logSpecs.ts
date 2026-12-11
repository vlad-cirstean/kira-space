import type { Locator, Page } from '@playwright/test';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { IPC } from './ipcChannels';

/** `n` stdout chunks, the first ANSI-green: ~18 px each, far above the default viewport. */
export const longLog = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    seq: i + 1,
    at: 1_000 + i,
    stream: 'stdout',
    text: `${i === 0 ? '\u001b[32mfirst\u001b[0m' : `line ${i + 1}`} of the log\n`,
  }));

export async function dragSelect(page: Page, rows: Locator): Promise<string> {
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
  return page.evaluate(() => window.getSelection()?.toString() ?? '');
}

/** The `longLog(n)` text as Copy log writes it: ANSI stripped, one line each. */
export const longLogText = (n: number) =>
  ['first of the log', ...Array.from({ length: n - 1 }, (_, i) => `line ${i + 2} of the log`)].join(
    '\n',
  );

/** Replaces the clipboard write with a recorder in `window.__clipboard`. */
export async function stubClipboard(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const w = window as unknown as { __clipboard: string[] };
    w.__clipboard = [];
    navigator.clipboard.writeText = async (text: string) => {
      w.__clipboard.push(text);
    };
  });
  return () => page.evaluate(() => (window as unknown as { __clipboard: string[] }).__clipboard);
}

/** Opens `run`'s log tab from the Operations panel with `chunks` as its log. */
export async function openRunLog(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  script: unknown,
  run: unknown & { id: string },
  chunks: unknown,
): Promise<{ page: Page; log: Locator }> {
  const { window: page } = await relaunch({
    control: [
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
