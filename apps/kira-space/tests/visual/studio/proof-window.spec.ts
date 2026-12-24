import { onWeb } from '@workbench/testing/ui/driver/web';
import { expect, look, part, studioTest as test } from '../../ui/fixtures';
import {
  bigTable,
  explainedControl,
  LONG_QUERY,
  markdownControl,
  openProofWindow,
  proofControl,
  SESSION_ID,
  stepSnapshot,
  viewState,
} from '../../ui/studio/support/proof';
import { IPC } from '../../ui/support/ipcChannels';

// The proof window follows the review window's chrome; baselines catch layout or token drift on
// three surfaces.

const WINDOW = '[data-testid="proof-window"]';
const ready = (page: import('@playwright/test').Page) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible();

test('proof window, table step with a scrolled grid and a highlighted cell (P420)', async ({
  relaunch,
  uiServer,
}) => {
  const { window: page } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table', { data: bigTable(), query: LONG_QUERY }),
      stepSnapshot(SESSION_ID, 1, 2, 'document'),
      stepSnapshot(SESSION_ID, 1, 3, 'keyvalue'),
      {
        channel: IPC.proofViewState,
        response: [
          viewState(1, {
            resultScrollTop: 600,
            resultScrollLeft: 60,
            selection: { kind: 'cell', row: 30, col: 2 },
          }),
        ],
      },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await ready(page);
  await expect(page.locator(part('grid-cell-selected'))).toHaveCount(1);
  await look(page.locator(WINDOW), 'proof-table-step.png');
});

test('proof window, document step with an expanded row (P420)', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table'),
      stepSnapshot(SESSION_ID, 1, 2, 'document', {
        data: {
          documents: [
            { id: 'doc-1', body: { a: { nested: true }, z: 1 } },
            { id: 'doc-2', body: { title: 'Second' } },
          ],
        },
      }),
      stepSnapshot(SESSION_ID, 1, 3, 'keyvalue'),
      {
        channel: IPC.proofViewState,
        response: [viewState(2, { expanded: ['doc-1'], selectedRow: 0 })],
      },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await page.locator('[data-testid="tab"]', { hasText: '#2' }).click();
  await ready(page);
  await expect(page.locator('[data-testid="console-result-doc-row"]').first()).toBeVisible();
  await look(page.locator(WINDOW), 'proof-document-step.png');
});

test.describe('proof markdown', () => {
  test.use({ timezoneId: 'UTC' });

  const markdownShot = async (
    relaunch: (o: Record<string, unknown>) => Promise<{ window: import('@playwright/test').Page }>,
    url: string,
    tab: number,
    name: string,
  ) => {
    const { window: page } = await relaunch({ control: markdownControl(), timezoneId: 'UTC' });
    await openProofWindow(page, url);
    await page
      .locator('[data-testid="tab"]')
      .nth(tab - 1)
      .click();
    await ready(page);
    await expect(page.locator('[data-testid="proof-diagram"]')).toBeVisible();
    await onWeb(page, (web) =>
      expect(web.locator('[data-testid="proof-diagram"] svg')).toBeVisible(),
    );
    await look(page.locator(WINDOW), name);
  };

  test('table and bar chart (P794)', async ({ relaunch, uiServer }) => {
    await markdownShot(relaunch, uiServer.url, 1, 'proof-markdown-table-bar.png');
  });

  test('pie (P794)', async ({ relaunch, uiServer }) => {
    await markdownShot(relaunch, uiServer.url, 2, 'proof-markdown-pie.png');
  });
});

test('proof window, explanation and summary (P591)', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: explainedControl() });
  await openProofWindow(page, uiServer.url);
  await ready(page);
  await expect(page.locator('[data-testid="proof-summary"]')).toBeVisible();
  await look(page.locator(WINDOW), 'proof-explanation.png');
});
