import {
  type ScriptRunRestoreItem,
  scriptRunRestoreResultSchema,
  scriptRunRestoreStateSchema,
} from '@shared/domain/scriptRuns';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../mockRuntime';
import { wired } from './automationsWire';
import type { ScenarioEnv } from './env';

type Env = ScenarioEnv<
  | 'customScriptsList'
  | 'terminalClaim'
  | 'scriptRunsList'
  | 'scriptRunsReadLog'
  | 'scriptRunsRestore'
  | 'scriptRunsRestoreDismiss'
  | 'scriptRunsRestoreState'
  | 'terminalOpen'
  | 'terminalResize'
>;

export interface Options {
  /** Both apps' extra boot answers, e.g. Kira Space's window mode. */
  extraBase: readonly ControlSnapshot[];
  modeTab: (page: UiPage) => UiLocator;
}

// The Runs banner after a restart and the shared restore dialog it opens. Backend half: termflow
// TestRunsRestore.
export function registerRestoreScenarios(env: Env, options: Options): void {
  const { contract, ipc: IPC } = env;
  const test = wired(env.test);

  const state = () =>
    contract('runs-restore', 'ScriptRunsService.RestoreState#pending', {
      schema: scriptRunRestoreStateSchema,
    });
  const args = () =>
    contract<{ items: unknown[] }>('runs-restore', 'args:ScriptRunsService.Restore');
  const result = () =>
    contract('runs-restore', 'ScriptRunsService.Restore', { schema: scriptRunRestoreResultSchema });
  const named = (name: string): ScriptRunRestoreItem => {
    const item = state().items.find((i) => i.scriptName === name);
    if (!item) throw new Error(`no restore item ${name}`);
    return item;
  };
  const TOKEN = 'tok-restore-1';

  // The two normal scripts the confirmed runs open terminals for.
  const script = (item: ScriptRunRestoreItem) => ({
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
  });

  const base = (...offers: unknown[]): ControlSnapshot[] => [
    ...options.extraBase,
    { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
    { channel: IPC.terminalResize, response: null },
    {
      channel: IPC.terminalClaim,
      error: { code: 'E_CONTRACT', message: 'terminal is not waiting for a window' },
    },
    { channel: IPC.scriptRunsList, response: [] },
    { channel: IPC.scriptRunsReadLog, response: { chunks: [], truncated: false } },
    {
      channel: IPC.customScriptsList,
      response: { collections: [], scripts: [script(named('plain')), script(named('param'))] },
    },
    ...offers.map((response) => ({ channel: IPC.scriptRunsRestoreState, response })),
  ];

  // The Go result with the terminal token a spec can recognise.
  const started = () => ({
    items: result().items.map((o) =>
      o.started?.terminal
        ? { ...o, started: { ...o.started, terminal: { ...o.started.terminal, token: TOKEN } } }
        : o,
    ),
  });

  const banner = (page: UiPage) => page.locator('[data-testid="runs-restore-banner"]');
  const dialog = (page: UiPage) => page.locator('[data-testid="restore-dialog"]');
  const row = (page: UiPage, id: string) =>
    page.locator(`[data-testid="restore-row"][data-id="${id}"]`);
  const calls = (control: { log(): { channel: string; args?: unknown }[] }, channel: string) =>
    control.log().filter((e) => e.channel === channel);

  async function openDialog(page: UiPage): Promise<void> {
    await options.modeTab(page).click();
    await banner(page).locator('[data-testid="runs-restore-review"]').click();
    await expect(dialog(page)).toBeVisible();
  }

  test('contract: nothing opens at start; the banner counts the runs and Review lists them', async ({
    relaunch,
  }) => {
    const { window: page, control } = await relaunch({ control: base(state(), state()) });
    await expect(page.locator('[data-testid="mode-tab"]').first()).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
    await options.modeTab(page).click();
    await expect(banner(page)).toContainText('4 scripts were running when');
    await expect(dialog(page)).toHaveCount(0);

    await banner(page).locator('[data-testid="runs-restore-review"]').click();
    await expect(dialog(page)).toBeVisible();
    for (const name of ['plain', 'param', 'smart']) {
      const r = row(page, named(name).runId);
      await expect(r).toHaveAttribute('data-availability', 'ready');
      await expect(r.locator('[data-slot="checkbox"]')).toBeChecked();
    }
    await expect(row(page, named('plain').runId)).toContainText(named('plain').command);
    await expect(row(page, named('plain').runId)).toContainText(named('plain').cwd);
    await expect(row(page, named('smart').runId)).toContainText('Continues its conversation');
    await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('3 of 3 selected');

    await page.locator('[data-testid="restore-unavailable-toggle"]').click();
    const blocked = row(page, named('secret').runId);
    await expect(blocked).toHaveAttribute('data-availability', 'unavailable');
    await expect(blocked).toContainText('Save the secret values in the script');
    expect(calls(control, IPC.scriptRunsRestore)).toHaveLength(0);
  });

  test('contract: deselecting one and confirming starts the rest and keeps the banner', async ({
    relaunch,
  }) => {
    const remaining = {
      items: state().items.filter((i) => ['param', 'secret'].includes(i.scriptName)),
    };
    const { window: page, control } = await relaunch({
      control: [
        ...base(state(), state(), remaining),
        { channel: IPC.scriptRunsRestore, response: started() },
      ],
    });
    await openDialog(page);

    await row(page, named('param').runId).locator('[data-slot="checkbox"]').click();
    await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('2 of 3 selected');
    await page.locator('[data-testid="restore-submit"]').click();

    await expect(dialog(page)).toHaveCount(0);
    expect(calls(control, IPC.scriptRunsRestore)[0]?.args).toEqual(args());
    // The terminal starts at the restore click: no tab is clicked, the view never mounts.
    await expect
      .poll(() => {
        const open = calls(control, IPC.terminalOpen)[0]?.args as
          | { scriptId?: string; scriptLaunchToken?: string }
          | undefined;
        return [open?.scriptId, open?.scriptLaunchToken];
      })
      .toEqual([named('plain').scriptId, TOKEN]);
    await expect(banner(page)).toContainText('2 scripts were running when');
  });

  test('Select none disables Restore, Select all brings it back, Escape keeps the banner', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch({ control: base(state(), state()) });
    await openDialog(page);
    const submit = page.locator('[data-testid="restore-submit"]');
    await expect(submit).toBeEnabled();

    await page.locator('[data-testid="restore-select-none"]').click();
    await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('0 of 3 selected');
    await expect(submit).toBeDisabled();
    await page.locator('[data-testid="restore-select-all"]').click();
    await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('3 of 3 selected');
    await expect(submit).toBeEnabled();

    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await expect(banner(page)).toBeVisible();
  });

  test('Don’t restore forgets the offer and the banner goes', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: [
        ...base(state(), state(), { items: [] }),
        { channel: IPC.scriptRunsRestoreDismiss, response: null },
      ],
    });
    await openDialog(page);
    await page.locator('[data-testid="restore-dismiss"]').click();

    await expect(banner(page)).toHaveCount(0);
    expect(calls(control, IPC.scriptRunsRestoreDismiss)).toHaveLength(1);
    expect(calls(control, IPC.scriptRunsRestore)).toHaveLength(0);
  });

  test('a failed item keeps the dialog open with its row error', async ({ relaunch }) => {
    const plain = named('plain');
    const failed = {
      items: [
        {
          runId: plain.runId,
          started: null,
          code: 'E_CONFLICT',
          error: 'The script changed since the preview. Preview it again.',
        },
      ],
    };
    const { window: page } = await relaunch({
      control: [
        ...base(state(), state(), state()),
        { channel: IPC.scriptRunsRestore, response: failed },
      ],
    });
    await openDialog(page);
    await page.locator('[data-testid="restore-submit"]').click();

    await expect(row(page, plain.runId).locator('[data-testid="restore-row-error"]')).toContainText(
      'changed since the preview',
    );
    await expect(dialog(page)).toBeVisible();
  });

  // Backend half: termflow TestRunsRestore.
  test('each restored terminal script starts at once with its own token', async ({ relaunch }) => {
    const plain = named('plain');
    const param = named('param');
    const outcome = (item: ScriptRunRestoreItem, token: string) => ({
      runId: item.runId,
      started: { runId: '', terminal: { token, cwd: item.cwd } },
    });
    const { window: page, control } = await relaunch({
      control: [
        ...base(state(), state(), { items: [] }),
        {
          channel: IPC.scriptRunsRestore,
          response: { items: [outcome(plain, 'tok-plain'), outcome(param, 'tok-param')] },
        },
      ],
    });
    await openDialog(page);
    await row(page, named('smart').runId).locator('[data-slot="checkbox"]').click();
    await expect(page.locator('[data-testid="restore-selection"]')).toHaveText('2 of 3 selected');
    await page.locator('[data-testid="restore-submit"]').click();
    await expect(dialog(page)).toHaveCount(0);

    const tabs = page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]');
    await expect(tabs).toHaveCount(2);
    const opened = () =>
      calls(control, IPC.terminalOpen).map((c) => {
        const a = c.args as { scriptId?: string; scriptLaunchToken?: string };
        return [a.scriptId, a.scriptLaunchToken];
      });
    await expect.poll(opened).toContainEqual([plain.scriptId, 'tok-plain']);
    await expect.poll(opened).toContainEqual([param.scriptId, 'tok-param']);
    // Showing a tab reattaches the live session: never a second open of its token.
    await tabs.filter({ hasText: 'plain' }).click();
    await tabs.filter({ hasText: 'param' }).click();
    await expect(page.getByText('This run expired')).toHaveCount(0);
    const count = (token: string) => opened().filter((o) => o[1] === token).length;
    expect(count('tok-plain')).toBe(1);
    expect(count('tok-param')).toBe(1);
  });

  test('a restored script that fails to start keeps the dialog open with its row error', async ({
    relaunch,
  }) => {
    const plain = named('plain');
    const result = {
      items: [
        {
          runId: plain.runId,
          started: { runId: '', terminal: { token: 'tok-plain', cwd: plain.cwd } },
        },
      ],
    };
    const { window: page } = await relaunch({
      control: [
        // One terminalOpen snapshot answers every call: drop base's shell reply.
        ...base(state(), state(), state()).filter((c) => c.channel !== IPC.terminalOpen),
        { channel: IPC.scriptRunsRestore, response: result },
        { channel: IPC.terminalOpen, error: { code: 'E_CONFLICT', message: 'This run expired.' } },
      ],
    });
    await openDialog(page);
    await row(page, named('param').runId).locator('[data-slot="checkbox"]').click();
    await row(page, named('smart').runId).locator('[data-slot="checkbox"]').click();
    await page.locator('[data-testid="restore-submit"]').click();

    await expect(row(page, plain.runId).locator('[data-testid="restore-row-error"]')).toContainText(
      'This run expired.',
    );
    await expect(dialog(page)).toBeVisible();
  });
}
