import type { ConnectionSummary } from '@shared/domain/connection';
import type { ConnectionConfigView, ConnectionFileDetail } from '@shared/domain/connectionConfig';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../../../ipc/support/types';
import type { studioTest as test } from '../../fixtures';
import { contract } from '../../support/contract';
import { IPC } from '../../support/ipcChannels';
import { connectionRow } from './tree';

const FILE = 'local.yaml';
const dlg = '[data-testid="connection-file-dialog"]';

const list = () => contract<ConnectionSummary[]>('connection-files', 'ConnectionsService.List');
const view = () =>
  contract<ConnectionConfigView>('connection-files', 'ConnectionConfigService.View');

export type Relaunch = Parameters<Parameters<typeof test>[2]>[0]['relaunch'];

/**
 * Opens `tab` of the connection dialog on the mocked `Local` connection whose config file reads
 * as `file`; `extra` channels follow the four config channels.
 */
export async function openConnectionTab(
  relaunch: Relaunch,
  file: { text: string; value: unknown },
  tab = 'mcp',
  extra: ControlSnapshot[] = [],
) {
  const base = contract<ConnectionFileDetail>('connection-form', 'file#read');
  const detail = { ...base, file: FILE, id: list()[0]?.id ?? '', text: file.text };
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: list() },
      { channel: IPC.connectionConfigView, response: view() },
      { channel: IPC.connectionConfigFile, response: detail },
      {
        channel: IPC.connectionConfigForm,
        response: { problem: null, text: file.text, value: file.value },
      },
      ...extra,
    ],
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await expect(page.locator(dlg)).toBeVisible();
  await page.locator(`[data-testid="connection-tab-${tab}"]`).click();
  return { page, control };
}

/** The edits of the latest `Form` call, one `path=value` each. */
export function lastEdits(control: { log(): { channel: string; args: unknown }[] }) {
  const call = control
    .log()
    .filter((e) => e.channel === IPC.connectionConfigForm)
    .at(-1)?.args as { edits: { path: string[]; value?: unknown; unset: boolean }[] } | undefined;
  return call?.edits.map(
    (e) => `${e.path.join('.')}=${e.unset ? 'unset' : JSON.stringify(e.value)}`,
  );
}
