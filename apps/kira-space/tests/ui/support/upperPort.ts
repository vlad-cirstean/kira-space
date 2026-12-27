import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { clipboard } from '@workbench/testing/ui/driver/ops';

/** Where the caret stands in a focused field: the text before it is selected and copied. */
export async function caretAt(field: UiLocator): Promise<number> {
  const page = field.page();
  await page.keyboard.press('ControlOrMeta+Shift+Home');
  await page.keyboard.press('ControlOrMeta+c');
  return (await clipboard.read(page)).length;
}
