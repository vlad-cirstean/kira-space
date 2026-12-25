// The `runs-environment` scenario the run-file specs share: its mocks and the test that serves them.

import {
  runFormResultSchema,
  scriptFileViewSchema,
  scriptsSnapshotSchema,
} from '@shared/domain/scripts';
import { completing } from '@workbench/testing/ui/scenarios/automationsWire';
import { test as baseTest } from '../fixtures';
import { contract } from './contract';
import { IPC } from './ipcChannels';

export const test = baseTest.extend({
  relaunch: async ({ relaunch }, use) => {
    await use(completing(relaunch));
  },
});

export const SC = 'runs-environment';
export const origins = { http: 'http://flow.test' };
export const read = contract(SC, 'CustomScriptsService.Form#read', { schema: runFormResultSchema });

const list = contract(SC, 'CustomScriptsService.List', { schema: scriptsSnapshotSchema, origins });
const file = contract(SC, 'CustomScriptsService.File#off', { schema: scriptFileViewSchema });

/** The run file's mocks, its form answering `form`. */
export function runFileControl(form: unknown = read) {
  return [
    { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
    { channel: IPC.customScriptsList, response: list },
    { channel: IPC.customScriptsFile, response: file },
    { channel: IPC.customScriptsForm, response: form },
  ];
}
