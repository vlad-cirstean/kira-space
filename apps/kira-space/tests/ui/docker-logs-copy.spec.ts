import { expect, scroll, studioTest as test } from './fixtures';
import { installClipboardSpy, lastClipboardWrite } from './studio/support/clipboard';
import { openContainer, openDocker, setupDocker } from './studio/support/dockerFixture';
import { copyRows, logContentHeight } from './support/logSpecs';
import { emitWailsEvent } from './support/mockRuntime';

const TOTAL = 20_050;
const CAP = 20_000;
const BATCH = 5_000;

// J-DKR-015: the viewer keeps the newest 20,000 lines of a live follow; a copy carries exactly the
// selected rows' text.
test('docker logs: a live follow keeps the newest 20000 lines and a selection copies exactly', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'logs');
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  const { streamId } = docker.calls('LogsOpen')[0].args as { streamId: string };

  for (let from = 1; from <= TOTAL; from += BATCH) {
    const lines = [];
    for (let n = from; n < from + BATCH && n <= TOTAL; n++) {
      lines.push({ stream: 'stdout', text: `line ${n}` });
    }
    await emitWailsEvent(page, 'kira:docker:logs', { streamId, lines, ended: false });
  }

  const rows = page.locator('[data-testid="docker-log-line"]');
  const scroller = page.locator('[data-testid="docker-log"]');
  await expect(rows.last()).toHaveText(`line ${TOTAL}`);

  await scroll(scroller).to({ top: 0 });
  await expect(rows.first()).toHaveAttribute('data-index', '0');
  await expect(rows.first()).toHaveText(`line ${TOTAL - CAP + 1}`);
  const rowHeight = (await rows.first().boundingBox())?.height ?? 0;
  expect(await logContentHeight(scroller)).toBe(CAP * rowHeight);

  const want = Array.from({ length: 5 }, (_, i) => `line ${TOTAL - CAP + 1 + i}`);
  await expect(rows.nth(4)).toHaveText(want[4] ?? '');
  const copied = await copyRows(page, rows, 0, 4);
  expect(copied.trim().split(/\r?\n/)).toEqual(want);
});

test('docker logs: Copy log with a filter writes only the matching lines', async ({ relaunch }) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'logs');
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  const { streamId } = docker.calls('LogsOpen')[0].args as { streamId: string };

  const texts = ['boom one', 'quiet', 'boom two'];
  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId,
    lines: texts.map((text) => ({ stream: 'stdout', text })),
    ended: false,
  });
  const rows = page.locator('[data-testid="docker-log-line"]');
  await expect(rows).toHaveCount(3);
  await page.locator('[data-testid="docker-logs-filter"]').fill('boom');
  await expect(rows).toHaveCount(2);
  await installClipboardSpy(page);
  await page.locator('[data-testid="docker-logs-copy"]').click();
  await expect.poll(() => lastClipboardWrite(page)).toBe('boom one\nboom two');
});
