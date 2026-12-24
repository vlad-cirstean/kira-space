import {
  type SessionRestoreResult,
  type SessionRestoreState,
  sessionRestoreResultSchema,
  sessionRestoreStateSchema,
} from '@shared/domain/sessionRestore';
import { expect, settle, test, type UiPage } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The one dialog a restart opens for scripts, Docker containers and agents.

const quit = () =>
  contract('session-restore', 'SessionRestoreService.State#afterQuit', {
    schema: sessionRestoreStateSchema,
  });
const dockerState = () =>
  contract('session-restore-docker', 'SessionRestoreService.State#docker', {
    schema: sessionRestoreStateSchema,
  });
const mixedArgs = () =>
  contract<{ scripts: unknown[]; docker: unknown; agents: unknown[] }>(
    'session-restore',
    'args:SessionRestoreService.Restore#mixed',
  );
const mixedResult = () =>
  contract('session-restore', 'SessionRestoreService.Restore#mixed', {
    schema: sessionRestoreResultSchema,
  });
const partialResult = () =>
  contract('session-restore', 'SessionRestoreService.Restore#partial', {
    schema: sessionRestoreResultSchema,
  });

/** Scripts and agents from the quit offer, Docker from the engine offer. */
const full = (): SessionRestoreState => ({ ...quit(), docker: dockerState().docker });

const SCRIPT_TOKEN = 'tok-session-restore';
const withTerminalIds = (r: SessionRestoreResult): SessionRestoreResult => ({
  ...r,
  scripts: r.scripts.map((o) =>
    o.started?.terminal
      ? {
          ...o,
          started: { ...o.started, terminal: { ...o.started.terminal, token: SCRIPT_TOKEN } },
        }
      : o,
  ),
  // The contract masks terminal ids; each launch needs its own.
  agents: r.agents.map((a, i) =>
    a.launch ? { ...a, launch: { ...a.launch, terminalId: `term-restore-${i}` } } : a,
  ),
});

const plainScript = (s: SessionRestoreState) => {
  const item = s.scripts[0];
  if (!item) throw new Error('no script in the contract');
  return {
    id: item.scriptId,
    kind: 'script',
    params: [],
    smart: null,
    name: item.scriptName,
    command: item.command,
    workingDir: '',
    dirMode: 'kira',
    useAdeDir: false,
    color: item.color,
    collection: '',
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
    schedule: null,
    environment: '',
    mcp: null,
    savedSecrets: [],
  };
};

const base = (state: SessionRestoreState, claim = true) => [
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  { channel: IPC.scriptRunsList, response: [] },
  { channel: IPC.scriptRunsReadLog, response: { chunks: [], truncated: false } },
  {
    channel: IPC.customScriptsList,
    response: { collections: [], scripts: [plainScript(state)] },
  },
  { channel: IPC.sessionRestoreState, response: state },
  { channel: IPC.sessionRestoreClaim, response: claim },
  { channel: IPC.sessionRestoreClose, response: null },
];

const dialog = (page: UiPage) => page.locator('[data-testid="restore-dialog"]');
const row = (page: UiPage, id: string) =>
  page.locator(`[data-testid="restore-row"][data-id="${id}"]`);
const check = (page: UiPage, id: string) =>
  row(page, id).locator('[data-testid="restore-row-toggle"]');
const option = (page: UiPage, id: string) =>
  row(page, id).locator('[data-testid="restore-option-toggle"]');

test('contract: the dialog opens at launch with Scripts, Docker and Agents and the Continue defaults', async ({
  relaunch,
}) => {
  const state = full();
  const { window: page, control } = await relaunch({ control: base(state) });

  await expect(dialog(page)).toBeVisible();
  await expect(page.locator('[data-testid="restore-group"]')).toHaveCount(3);
  const shown = await page.locator('[data-testid="restore-group"]').all();
  const groups = await Promise.all(shown.map((e) => e.getAttribute('data-group')));
  expect(groups).toEqual(['Scripts', 'Docker', 'Agents']);
  await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('4 of 4 selected');

  for (const a of state.agents) {
    await expect(check(page, a.id)).toBeChecked();
    await expect(option(page, a.id)).toBeChecked({ checked: a.continueDefault });
  }
  await expect(page.locator('[data-testid="restore-dismiss"]')).toHaveCount(0);
  expect(calls(control, IPC.sessionRestoreClaim)).toHaveLength(1);
  expect(calls(control, IPC.sessionRestoreRestore)).toHaveLength(0);
});

test('the X closes the dialog and restores nothing', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: base(full()) });
  await expect(dialog(page)).toBeVisible();

  await page.locator('[data-testid="restore-close"]').click();

  await expect(dialog(page)).toHaveCount(0);
  expect(calls(control, IPC.sessionRestoreClose)).toHaveLength(1);
  expect(calls(control, IPC.sessionRestoreRestore)).toHaveLength(0);
});

test('unchecking Resume unchecks and disables Continue; a required Continue stays checked', async ({
  relaunch,
}) => {
  const state = full();
  const [first, busy] = state.agents;
  if (!first || !busy) throw new Error('contract agents missing');
  const required = { ...first, continue: 'required' as const };
  const { window: page } = await relaunch({
    control: base({ ...state, agents: [required, busy, ...state.agents.slice(2)] }),
  });
  await expect(dialog(page)).toBeVisible();

  await expect(option(page, required.id)).toBeChecked();
  await expect(option(page, required.id)).toBeDisabled();
  await expect(option(page, busy.id)).toBeEnabled();

  await check(page, busy.id).click();
  await expect(option(page, busy.id)).not.toBeChecked();
  await expect(option(page, busy.id)).toBeDisabled();
  await check(page, busy.id).click();
  await expect(option(page, busy.id)).toBeEnabled();
});

test('contract: Restore sends the chosen items, starts the script without opening Automations, opens the agent terminals, then closes', async ({
  relaunch,
}) => {
  const state = full();
  const result = withTerminalIds(mixedResult());
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      ...base(state),
      { channel: IPC.sessionRestoreRestore, response: result },
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      // Nothing is detached to claim: the backend refuses, and the tab opens its own shell.
      { channel: IPC.terminalClaim, error: { code: 'E_CONTRACT', message: 'nothing to claim' } },
      { channel: IPC.terminalResize, response: null },
    ],
  });
  await expect(dialog(page)).toBeVisible();

  for (const c of state.docker.items) {
    const id = c.composeProject ? `project:${c.composeProject}` : c.id;
    await check(page, id).click();
  }
  await page.locator('[data-testid="restore-submit"]').click();

  await expect(dialog(page)).toHaveCount(0);
  expect(calls(control, IPC.sessionRestoreRestore)[0]?.args).toEqual(mixedArgs());
  await expect
    .poll(() =>
      calls(control, IPC.terminalOpen).map(
        (c) => (c.args as { scriptLaunchToken?: string }).scriptLaunchToken,
      ),
    )
    .toContain(SCRIPT_TOKEN);
  await page.locator('[data-testid="mode-tab"][data-mode="automations"]').click();
  await expect(
    page
      .locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]')
      .filter({ hasText: 'plain' }),
  ).toHaveCount(1);
  await expect
    .poll(() =>
      calls(control, IPC.terminalOpen).map((c) => (c.args as { terminalId?: string }).terminalId),
    )
    .toEqual(expect.arrayContaining(['term-restore-0', 'term-restore-1']));
});

test('contract: a partial result keeps the dialog open with the row errors and no toast', async ({
  relaunch,
}) => {
  const state = full();
  const [busy, idle] = state.agents;
  const script = state.scripts[0];
  const partial = partialResult();
  const scriptFail = partial.scripts[0];
  const agentFail = partial.agents[1];
  if (!busy || !idle || !script || !scriptFail || !agentFail)
    throw new Error('contract fixtures missing');
  const opened = withTerminalIds(partial).agents[0]?.launch;
  const result: SessionRestoreResult = {
    scripts: [{ ...scriptFail, runId: script.runId }],
    docker: null,
    agents: [
      { id: busy.id, launch: opened ?? null, code: '', error: '' },
      { ...agentFail, id: idle.id },
    ],
  };
  const { window: page, control } = await relaunch({
    control: [...base(state), { channel: IPC.sessionRestoreRestore, response: result }],
  });
  await expect(dialog(page)).toBeVisible();

  await page.locator('[data-testid="restore-submit"]').click();

  await expect(row(page, script.runId).locator('[data-testid="restore-row-error"]')).toContainText(
    scriptFail.error,
  );
  await expect(row(page, idle.id).locator('[data-testid="restore-row-error"]')).toContainText(
    agentFail.error,
  );
  await expect(dialog(page)).toBeVisible();
  await settle(page, 'a failure toast would appear in this time', 2000);
  await expect(page.locator('[data-sonner-toast]')).toHaveCount(0);
  expect(
    calls(control, IPC.terminalOpen).filter(
      (c) => (c.args as { terminalId?: string }).terminalId === opened?.terminalId,
    ),
  ).toHaveLength(1);
});

test('nothing ready: no claim and no dialog', async ({ relaunch }) => {
  const state = full();
  const idle: SessionRestoreState = {
    ...state,
    scripts: state.scripts.map((s) => ({ ...s, status: 'gone' as const, reason: 'Gone.' })),
    docker: { ...state.docker, state: 'none', items: [] },
    agents: state.agents.map((a) => ({ ...a, state: 'unavailable' as const, reason: 'Gone.' })),
  };
  const { window: page, control } = await relaunch({ control: base(idle) });
  await expect(page.locator('[data-testid="mode-tab"]').first()).toBeVisible();

  await expect(dialog(page)).toHaveCount(0);
  expect(calls(control, IPC.sessionRestoreClaim)).toHaveLength(0);
});

test('another window won the claim: no dialog here', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: base(full(), false) });
  await expect(page.locator('[data-testid="mode-tab"]').first()).toBeVisible();

  await expect.poll(() => calls(control, IPC.sessionRestoreClaim)).toHaveLength(1);
  await expect(dialog(page)).toHaveCount(0);
});
