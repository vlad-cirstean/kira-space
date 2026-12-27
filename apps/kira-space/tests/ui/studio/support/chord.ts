import type { UiPage } from '@workbench/testing/ui/driver/api';
import { isMacUserAgent } from '@workbench/testing/ui/driver/helpers';

/**
 * The app's primary-modifier chord for `key`, read from the UA like `keys.ts`: WebKit reports Mac
 * everywhere, so `ControlOrMeta` is wrong.
 */
export async function primaryChord(page: UiPage, key: string): Promise<string> {
  const isMac = await isMacUserAgent(page);
  return `${isMac ? 'Meta' : 'Control'}+${key}`;
}
