import { registerFormScenarios } from '@workbench/testing/ui/scenarios/automationsForm';
import { test } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A run file as a form and as YAML over one draft. Backend half: termflow TestRunsForm.

registerFormScenarios(
  { test, contract, ipc: IPC },
  {
    extraBase: [{ channel: IPC.windowsEnsure, response: { mode: 'git' } }],
    modeTab: (page) => page.locator('[data-testid="mode-tab"][data-mode="automations"]'),
  },
);
