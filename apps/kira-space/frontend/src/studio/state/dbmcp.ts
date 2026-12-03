import type { DbMcpInstallResult, DbMcpStatus } from '@shared/domain/dbmcp';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { useSettingsStore } from '../../state/settings';
import { control } from '../bridge/control';

// Database MCP section store: status plus last action, hydrated at boot (main.ts).
const DEFAULT_STATUS: DbMcpStatus = {
  running: false,
  command: '',
  agentAvailable: false,
  probed: [],
  expiresAt: '',
  error: '',
};

export const useDbMcpStore = defineStore('dbMcp', () => {
  const state = reactive({
    status: DEFAULT_STATUS as DbMcpStatus,
    installResult: null as DbMcpInstallResult | null,
  });

  async function hydrateDbMcp(): Promise<void> {
    state.status = await control.dbMcpStatus();
  }

  // Applies at once, bypassing the dialog's draft/Save: SetEnabled persists and starts or stops the instance in one call. `serverEnabled` is set from the confirmed argument, not the later kira:settings:changed echo, so the toggle never lags the click.
  async function setDbMcpEnabled(enabled: boolean): Promise<void> {
    state.status = await control.dbMcpSetEnabled(enabled);
    useSettingsStore().dbMcp.serverEnabled = enabled;
    // A fresh enable/disable makes any previous install outcome stale.
    state.installResult = null;
  }

  // Covers an app restart with no plaintext held: shown in place of the command when status.running is true and status.command is empty.
  async function regenerateDbMcpToken(): Promise<void> {
    state.status = await control.dbMcpRegenerate();
  }

  async function installDbMcpAgent(): Promise<void> {
    state.installResult = await control.dbMcpInstallAgent();
  }

  return {
    ...toRefs(state),
    hydrateDbMcp,
    setDbMcpEnabled,
    regenerateDbMcpToken,
    installDbMcpAgent,
  };
});
