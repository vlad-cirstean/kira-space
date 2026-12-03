import { defaultLayout } from '@shared/domain/layout';
import type { SecretStorageStatus } from '@shared/domain/secrets';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import { IPC } from './ipcChannels';
import type { ControlSnapshot } from './types';

const KEYCHAIN_AVAILABLE: SecretStorageStatus = {
  available: true,
  backend: 'keychain',
  insecureFallback: false,
  reason: null,
};

/** Every `tests/ui/` spec's `relaunch()` starts from this. */
export const EMPTY_BOOT_SNAPSHOTS: readonly ControlSnapshot[] = [
  { channel: IPC.layoutGetAll, response: defaultLayout },
  { channel: IPC.settingsGetAll, response: defaultSettings },
  { channel: IPC.codeWorkspaceListRepos, response: [] },
  { channel: IPC.tabsList, response: [] },
  {
    channel: IPC.customScriptsList,
    response: {
      dir: '/home/test/runs',
      collections: [],
      scripts: [],
      problems: [],
      secretStorage: {
        available: true,
        backend: 'keychain',
        insecureFallback: false,
        reason: null,
      },
    },
  },
  { channel: IPC.scriptRunsList, response: [] },
  { channel: IPC.promptsList, response: [] },
  // The databases module's bootstrap(): its own connections, mask-rule counts and ops.
  { channel: IPC.connectionsList, response: [] },
  { channel: IPC.connectionsStates, response: [] },
  { channel: IPC.connectionsSecretsStatus, response: KEYCHAIN_AVAILABLE },
  { channel: IPC.maskRulesCounts, response: {} },
  { channel: IPC.opsRecent, response: [] },
];

/** A spec's own snapshot for a channel replaces the default outright, rather than being appended
 *  after it — mockRuntime.ts answers a channel's snapshots in fixture order, so appending would
 *  make the boot-time call consume the (still-empty) default and never reach the spec's data. */
export function mergeBootSnapshots(overrides: readonly ControlSnapshot[]): ControlSnapshot[] {
  const overridden = new Set(overrides.map((s) => s.channel));
  return [...EMPTY_BOOT_SNAPSHOTS.filter((s) => !overridden.has(s.channel)), ...overrides];
}
