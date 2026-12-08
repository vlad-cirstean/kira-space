import { t } from '@theme/i18n';
import type { TerminalHostDeps, TerminalHostTabState } from './terminalHost';

/** Starts a launch tab's session without its view; throws when the start fails. The view mounts
 * later and reattaches. */
export async function startLaunchSession(
  host: Pick<TerminalHostDeps, 'openTerminalSession' | 'terminalSession'>,
  tabId: string,
  tab: Pick<TerminalHostTabState, 'cwd' | 'command' | 'launchKind' | 'scriptId' | 'launchToken'>,
): Promise<void> {
  await host.openTerminalSession(
    tabId,
    '',
    tab.cwd,
    80,
    24,
    tab.command,
    tab.launchKind,
    tab.scriptId ?? '',
    tab.launchToken ?? '',
  );
  const s = host.terminalSession(tabId);
  if (s?.status === 'failed') throw new Error(s.error || t('workbench.terminal.startFailed.error'));
}
