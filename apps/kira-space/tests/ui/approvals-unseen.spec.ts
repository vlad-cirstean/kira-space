import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, part, studioTest as test } from './fixtures';
import { dbQueryItem } from './support/approvalItems';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Nothing an approval does may be off the card: what it uploads, what it filters, what each flag
// does and every line of its statement.

const t = (id: string) => `[data-testid="${id}"]`;
const exec = (key: string) => contract<ApprovalItem>('dbmcp-exec', key);

test('a curl form upload names the file it sends', async ({ relaunch }) => {
  const it = exec('curlWrite');
  const payload = it.payload as { request: Record<string, unknown> };
  const form = {
    contentType: 'application/x-www-form-urlencoded',
    text: '',
    truncated: false,
    form: [{ name: 'file', value: '@/etc/passwd' }],
  };
  const upload = { ...it, payload: { ...payload, request: { ...payload.request, body: form } } };
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(upload)]);
  await expect(page.locator(t('api-approval-form'))).toContainText('@/etc/passwd');
});

test('a filtered answer says what it selects', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(exec('selectText'))]);
  await expect(page.locator(t('exec-approval-select'))).toContainText('test("ERROR")');
});

test('a run that keeps a value says so', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(exec('keepLogin'))]);
  await expect(page.locator(t('exec-approval-keeps'))).toContainText('login');
});

test("an outside command's flag notes show beside it", async ({ relaunch }) => {
  const it = exec('outsideNotes');
  const { notes } = it.payload as { notes: { text: string }[] };
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  for (const note of notes) {
    await expect(page.locator(t('exec-approval-box-raw'))).toContainText(note.text);
  }
});

test('the last line of a long statement is inside its box in a narrow window', async ({
  relaunch,
}) => {
  const base = dbQueryItem('db.query:wide', 1);
  // Twice a wide dialog's row, which this narrow one breaks into three.
  const long = `-- ${'col, '.repeat(35)}`;
  const statement = [...Array.from({ length: 6 }, () => long), 'DELETE FROM orders;'].join('\n');
  const it = { ...base, payload: { ...(base.payload as object), statement } };
  const { window: page } = await relaunch({});
  await page.setViewportSize({ width: 640, height: 900 });
  await pushApprovals(page, [liveItem(it)]);
  const box = page.locator(t('db-mcp-approval-statement'));
  const last = box.locator(part('editor-line')).filter({ hasText: 'DELETE' });
  await expect(last).toHaveCount(1);
  await expect
    .poll(async () => {
      const [line, frame] = [await last.boundingBox(), await box.boundingBox()];
      return line && frame ? line.y + line.height - (frame.y + frame.height) : 999;
    })
    .toBeLessThanOrEqual(1);
});

test('a held approve chord answers once, not the item that follows', async ({ relaunch }) => {
  const first = liveItem(dbQueryItem('db.query:first', 1));
  const next = liveItem(dbQueryItem('db.query:next', 2), 600, first.createdAt + 1);
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk([first.id]) }],
  });
  const answers = () => control.log().filter((e) => e.channel === IPC.approvalsAnswer);
  await pushApprovals(page, [first, next]);
  await expect(page.locator(t('approvals-position'))).toHaveText('1 of 2');
  // A prompt takes no chord until it has been up a moment.
  const armed = () =>
    expect(page.locator(t('approvals-dialog'))).toHaveAttribute('data-chords-armed', 'true');
  await armed();
  await page.keyboard.down('Control');
  await page.keyboard.down('Enter');
  await expect.poll(answers).toHaveLength(1);
  await pushApprovals(page, [next]);
  await expect(page.locator(t('approvals-position'))).toHaveCount(0);
  await armed();
  // Still held: the key repeats onto an item nobody has read.
  await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  await page.keyboard.up('Control');
  expect(answers()).toHaveLength(1);
});
