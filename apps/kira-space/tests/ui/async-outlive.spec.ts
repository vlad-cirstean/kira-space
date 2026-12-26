import type { QuitStatus } from '@shared/domain/prompts';
import { expect } from '@workbench/testing/ui/driver/expect';
import { routed, showConfirmDialog } from '@workbench/testing/ui/prompts';
import { test } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A prompt's status read and its buttons are separate: a late read frees no button.

const testid = (id: string) => `[data-testid="${id}"]`;

test('a status read that lands after a press leaves the prompt inert', async ({ relaunch }) => {
  const status = contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#asking');
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.lifecycleQuitStatus, response: status, hold: true },
      { channel: IPC.lifecycleConfirmQuit, hold: true },
      { channel: IPC.lifecycleCancelQuit },
    ],
  });
  const dialog = await showConfirmDialog(page, routed('quit', 'app'));
  const confirm = dialog.locator(testid('confirm-dialog-confirm'));

  await confirm.click();
  await expect(confirm).toBeDisabled();
  control.release(IPC.lifecycleQuitStatus);
  await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
    '1 agent and 1 script are running.',
  );
  await expect(confirm).toBeDisabled();
  await expect(dialog.locator(testid('confirm-dialog-cancel'))).toBeDisabled();
});
