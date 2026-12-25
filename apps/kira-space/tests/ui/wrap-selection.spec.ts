import { expect, test } from './fixtures';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { expectWrapsSelection } from './support/wrapSelection';

test('a bracket typed over a selection wraps it in the command palette', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await emitWailsEvent(page, IPC.commandPalette, undefined);
  const input = page.locator('[data-testid="command-palette-input"]');
  await expect(input).toBeVisible();
  await expectWrapsSelection(page, input);

  // Everything selected and retyped replaces it.
  await input.selectText();
  await page.keyboard.type('(');
  await expect(input).toHaveValue('(');
});
