import { registerStopWorkScenarios } from '@workbench/testing/ui/scenarios/stopWork';
import { test } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// The Stop all confirmation, on the mocked bridge.

registerStopWorkScenarios({ test, contract, ipc: IPC });
