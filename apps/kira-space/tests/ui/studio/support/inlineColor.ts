import { onWeb } from '@workbench/testing/ui/driver/web';
import { type UiLocator, type UiPage, webEval } from '../../fixtures';

/** The inline colour of a cell; GPUI marks have none, and the computed colour covers them. */
export async function inlineColorOf(page: UiPage, cell: UiLocator): Promise<string> {
  let inline = '';
  await onWeb(page, async () => {
    inline = await webEval(cell, (el) => (el as HTMLElement).style.color);
  });
  return inline;
}
