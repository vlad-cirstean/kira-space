import { DATA_OP } from '@shared/protocol/dataOps';
import type { PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { BUCKET_PATH, openS3Browse, S3_ID, s3Control } from './support/s3Fixture';

// The object upload: Upload is held while it is out, a refusal keeps the dialog, and a success
// re-reads the listing and opens the object, even when the dialog was closed meanwhile.

const mutateOf = (reply: Partial<PortSnapshot>): PortSnapshot =>
  ({
    op: DATA_OP.mutate,
    payload: {
      connectionId: S3_ID,
      path: BUCKET_PATH,
      ops: [
        {
          kind: 'insert',
          values: { _key: 'report.csv', $file: '/tmp/report.csv', $contentType: 'text/csv' },
        },
      ],
    },
    delayMs: 1500,
    ...reply,
  }) as PortSnapshot;
const OK = mutateOf({ response: { kind: 'mutate', affectedRows: 1 } });

async function submitUpload(page: UiPage) {
  await openS3Browse(page);
  await page.click('[data-testid="browse-upload"]');
  await page.click('[data-testid="upload-choose-file"]');
  await expect(page.locator('[data-testid="upload-chosen-file"]')).toContainText('report.csv');
  await page.click('[data-testid="upload-submit"]');
}

const dialog = (page: UiPage) => page.locator('[data-testid="upload-dialog"]');
const objectTab = (page: UiPage) => page.locator('[data-testid="tab"][data-tab-kind="keyvalue"]');
const relisted = (control: Parameters<typeof calls>[0]) =>
  calls(control, IPC.treeChildren).filter((c) => (c.args as { refresh?: boolean }).refresh).length;

test('Upload is held while it is out, then opens the object and re-reads the listing', async ({
  relaunch,
}) => {
  const { window: page, stream, control } = await relaunch({ control: s3Control, stream: [OK] });
  await submitUpload(page);
  await expect(page.locator('[data-testid="upload-submit"]')).toHaveAttribute('aria-busy', 'true');

  await expect(dialog(page)).toHaveCount(0, { timeout: 15_000 });
  await expect(objectTab(page)).toHaveCount(1);
  await expect.poll(() => relisted(control)).toBe(1);
  expect((await stream.ops()).filter((o) => o.op === DATA_OP.mutate)).toHaveLength(1);
});

test('a refused upload shows the engine text and keeps the dialog', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: s3Control,
    stream: [mutateOf({ error: { code: 'E_QUERY', message: 'the upload was refused' } })],
  });
  await submitUpload(page);
  await expect(page.locator('[data-testid="upload-error"]')).toContainText(
    'the upload was refused',
    { timeout: 15_000 },
  );
  await expect(page.locator('[data-testid="upload-submit"]')).toBeEnabled();
  await expect(objectTab(page)).toHaveCount(0);
});

test('an upload finishing after its dialog closed still shows the object', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page, control } = await relaunch({ control: s3Control, stream: [OK] });
  await submitUpload(page);
  await page.click('[data-testid="upload-close"]');
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog(page)).toHaveCount(0);

  await expect(objectTab(page)).toHaveCount(1, { timeout: 15_000 });
  await expect.poll(() => relisted(control)).toBe(1);
  expect(consoleErrors).toEqual([]);
});
