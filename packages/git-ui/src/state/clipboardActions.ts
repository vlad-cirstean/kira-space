import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { logError } from '@workbench/bridge/log';
import type { BridgeClient } from '../bridge/client.ts';

export interface ClipboardOutcome {
  readonly ok: boolean;
  /** Caller's success message, or the shared failure message on a rejection. */
  readonly message: string;
}

/** The one path to the `Clipboard` port: a rejection is never silently swallowed and every site's wording matches.
 *  `message` is the success text and also `clipboard.write`'s `label` (host log only, never the copied text). */
export async function copyToClipboard(
  bridge: BridgeClient,
  text: string,
  message: string,
): Promise<ClipboardOutcome> {
  try {
    await bridge.request('clipboard.write', { text, label: message });
    return { ok: true, message };
  } catch (error) {
    logError('clipboard.write', `failed (${message})`, error);
    return { ok: false, message: t('common.copy.failed.error', { error: errorText(error) }) };
  }
}
