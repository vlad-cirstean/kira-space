import type { ContractJson } from '@workbench/testing/ui/contract';
import { boxCenter } from '@workbench/testing/ui/drag';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { isMacUserAgent } from '@workbench/testing/ui/webOnly';
import { calls } from '../../support/ipcCalls';
import { IPC } from '../../support/ipcChannels';

export function httpTab(id: string, order: number, active = false) {
  return {
    id,
    connectionId: null,
    workspaceId: null,
    path: 'request',
    kind: 'http-request',
    order,
    active,
    state: {
      method: 'GET',
      url: `https://api.example.com/${id}`,
      headers: [],
      bodyMode: 'none',
      body: '',
      requestPane: 'params',
      responsePane: 'history',
      responseView: 'pretty',
      requestPaneHeight: 0,
    },
  };
}

// A restored data tab has no pending edits, so no discard question.
export function dataTab(id: string, order: number, active = false) {
  return {
    id,
    connectionId: 'conn-x',
    workspaceId: null,
    path: `database:d/schema:s/table:${id}`,
    kind: 'data',
    order,
    active,
    state: {},
  };
}

type Control = Parameters<typeof calls>[0];

export const sentMoves = (control: Control) =>
  calls(control, IPC.tabsMove).map((e) => e.args as ContractJson);

export function lastSave(control: Control): string[] {
  const saves = calls(control, IPC.tabsSave);
  const last = saves[saves.length - 1]?.args as { tabs: { id: string }[] } | undefined;
  return (last?.tabs ?? []).map((t) => t.id);
}

export async function holdOutside(page: UiPage, chip: UiLocator): Promise<void> {
  const box = await chip.boundingBox();
  if (!box) throw new Error('chip has no box');
  const from = boxCenter(box);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, from.y, { steps: 5 });
  await page.mouse.move(-60, 200, { steps: 15 });
}

export async function primaryModifier(page: UiPage): Promise<'Meta' | 'Control'> {
  return (await isMacUserAgent(page)) ? 'Meta' : 'Control';
}

export async function toggleSelect(page: UiPage, chip: UiLocator): Promise<void> {
  await chip.click({ modifiers: [await primaryModifier(page)] });
}
