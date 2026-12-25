import type { UiPage } from '@workbench/testing/ui/driver/api';
import { onWeb } from '@workbench/testing/ui/driver/web';

/** Replaces the browser's clipboard write. Only a browser's can be made to reject or to hang;
 * another driver's write succeeds as it is. */
export async function stubClipboardWrite(page: UiPage, impl: string): Promise<void> {
  await onWeb(page, (web) =>
    web.evaluate((source) => {
      navigator.clipboard.writeText = new Function(
        `return (${source})`,
      )() as typeof navigator.clipboard.writeText;
    }, impl),
  );
}
