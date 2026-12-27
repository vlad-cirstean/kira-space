import { scriptRunSchema } from '@shared/domain/scriptRuns';
import { customScriptSchema } from '@shared/domain/scripts';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { lastClipboardWrite, recordClipboard } from '@workbench/testing/ui/driver/helpers';
import type { ControlSnapshot } from '../mockRuntime';
import { emitComplete, wired } from './automationsWire';
import type { ScenarioEnv } from './env';

type Env = ScenarioEnv<
  | 'customScriptsList'
  | 'terminalClaim'
  | 'scriptRunsRestoreState'
  | 'scriptRunsChanged'
  | 'scriptRunsList'
  | 'scriptRunsResolveDir'
  | 'scriptRunsStop'
  | 'terminalOpen'
  | 'terminalClose'
>;

export interface Options {
  extraBase: readonly ControlSnapshot[];
  modeTab: (page: UiPage) => UiLocator;
  /** The home directory the legacy-home notice shows for a script resolving to `dirPath`. */
}

export function registerRunsScenarios(env: Env, options: Options): void {
  const { contract, ipc: IPC } = env;
  const test = wired(env.test);

  // Automations runs on the mocked bridge: push events emitted by hand; terminal id is the client
  // tab id from the terminalOpen call.

  const SCRIPT = {
    id: 'script-1',
    kind: 'script',
    params: [],
    smart: null,
    name: 'Build all',
    command: 'make build',
    workingDir: '',
    dirMode: 'kira',
    useAdeDir: false,
    color: 'blue',
    collection: '',
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
    schedule: null,
    environment: '',
    mcp: null,
    savedSecrets: [],
  };

  const DIR = {
    path: '/kira/automations/script-1',
    mode: 'kira',
    base: '/kira',
    blocker: '',
    branch: '',
    pending: false,
  };

  const BASE: ControlSnapshot[] = [
    ...options.extraBase,
    { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
    { channel: IPC.terminalClose, response: null },
    {
      channel: IPC.terminalClaim,
      error: { code: 'E_CONTRACT', message: 'terminal is not waiting for a window' },
    },
    { channel: IPC.scriptRunsResolveDir, response: DIR },
    { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
    { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
  ];

  function run(terminalId: string, state: string, extra: Record<string, unknown> = {}) {
    const finished = state !== 'running';
    return {
      id: 'run-1',
      scriptId: SCRIPT.id,
      scriptName: SCRIPT.name,
      color: SCRIPT.color,
      kind: 'script',
      trigger: 'terminal',
      state,
      terminalId,
      cwd: DIR.path,
      command: SCRIPT.command,
      outcome: finished
        ? { status: state, reason: 'finished', source: 'exit', reported: false }
        : null,
      createdAt: 1_000,
      startedAt: 1_000,
      finishedAt: finished ? 4_000 : null,
      taskId: '',
      taskTitle: '',
      branchId: '',
      branchLabel: '',
      ...extra,
    };
  }

  async function startRun(page: UiPage, control: { log(): { channel: string; args?: unknown }[] }) {
    await page.locator(`[data-testid="script-${SCRIPT.id}"] [data-testid="script-play"]`).click();
    let terminalId = '';
    await expect
      .poll(() => {
        const e = control.log().find((x) => x.channel === IPC.terminalOpen);
        terminalId = (e?.args as { terminalId?: string } | undefined)?.terminalId ?? '';
        return terminalId;
      })
      .not.toBe('');
    return terminalId;
  }

  const modeTab = options.modeTab;

  test('the module is named Runs', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.scriptRunsRestoreState, response: { items: [] } }],
    });
    await expect(modeTab(page)).toHaveAccessibleName('Runs');
    await modeTab(page).click();
    await expect(page.locator('[data-testid="automations-panel"]')).toContainText('Runs');
    await expect(page.locator('[data-testid="automations-panel"]')).toContainText('No scripts');
    await expect(page.locator('[data-testid="automations-add"]')).toBeVisible();
    await expect(page.locator('[data-testid="automations-start"]')).toContainText(
      'Run a script from the panel',
    );
  });

  test('a run shows a spinner, a tab badge and the status bar count, then its result', async ({
    relaunch,
  }) => {
    const { window: page, control } = await relaunch({ control: BASE });
    await modeTab(page).click();
    const terminalId = await startRun(page, control);
    const open = control.log().find((e) => e.channel === IPC.terminalOpen);
    expect((open?.args as { scriptId?: string } | undefined)?.scriptId).toBe(SCRIPT.id);

    await emitComplete(page, IPC.scriptRunsChanged, run(terminalId, 'running'));
    await expect(
      page.locator(`[data-testid="script-${SCRIPT.id}"] [data-testid="script-running"]`),
    ).toBeVisible();
    await expect(page.locator('[data-testid="status-ops"]')).toHaveText('1');
    await expect(page.locator('[data-testid="run-row"][data-run-state="running"]')).toHaveCount(1);
    await expect(
      page.locator('[data-testid="script-run-strip"] [data-testid="run-status"]'),
    ).toHaveText('Running');

    await emitComplete(page, IPC.scriptRunsChanged, run(terminalId, 'done'));
    await expect(page.locator('[data-testid="status-ops"]')).toHaveCount(0);
    await expect(page.locator('[data-testid="run-row"]')).toHaveCount(0);
    await expect(page.locator('[data-testid="script-run-outcome"]')).toBeVisible();
    await expect(page.locator('[data-testid="tab-badge"]')).toHaveCount(1);
  });

  test('a failed run shows its reason and Copy for agent copies it', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({ control: BASE });
    await modeTab(page).click();
    const terminalId = await startRun(page, control);
    await recordClipboard(page);
    await emitComplete(
      page,
      IPC.scriptRunsChanged,
      run(terminalId, 'failed', {
        outcome: {
          status: 'failed',
          reason: 'exited with status 3',
          source: 'exit',
          reported: false,
          exitCode: 3,
        },
      }),
    );
    const outcome = page.locator('[data-testid="script-run-outcome"]');
    await expect(outcome.locator('[data-testid="run-outcome-reason"]')).toHaveText(
      'exited with status 3',
    );
    await outcome.locator('[data-testid="run-copy"]').click();
    await expect.poll(() => lastClipboardWrite(page)).toContain('exited with status 3');
    const copied = await lastClipboardWrite(page);
    expect(copied).toContain('Script: Build all');
    expect(copied).toContain('Exit code: 3');
  });

  test('Run again opens a second terminal for the same script', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({ control: BASE });
    await modeTab(page).click();
    const terminalId = await startRun(page, control);
    await emitComplete(page, IPC.scriptRunsChanged, run(terminalId, 'failed'));
    await page.locator('[data-testid="script-run-outcome"] [data-testid="run-again"]').click();
    await expect
      .poll(() => control.log().filter((e) => e.channel === IPC.terminalOpen).length)
      .toBe(2);
  });

  test('Stop on a running row stops that run', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: [...BASE, { channel: IPC.scriptRunsStop, response: null }],
    });
    await modeTab(page).click();
    const terminalId = await startRun(page, control);
    await emitComplete(page, IPC.scriptRunsChanged, run(terminalId, 'running'));
    await page.locator('[data-testid="run-row"] [data-testid="run-stop"]').click();
    await expect
      .poll(() => control.log().find((e) => e.channel === IPC.scriptRunsStop)?.args)
      .toEqual({ id: 'run-1' });
  });

  test('a blocked folder shows the reason and opens no terminal', async ({ relaunch }) => {
    const blocked = {
      ...DIR,
      blocker: '/kira/automations/script-1 is not a real folder: remove it',
    };
    const { window: page, control } = await relaunch({
      control: [
        ...BASE.filter((s) => s.channel !== IPC.scriptRunsResolveDir),
        { channel: IPC.scriptRunsResolveDir, response: blocked },
      ],
    });
    await modeTab(page).click();
    await page.locator(`[data-testid="script-${SCRIPT.id}"] [data-testid="script-play"]`).click();
    await expect(page.locator('[data-testid="script-error"]')).toHaveText(blocked.blocker);
    expect(control.log().some((e) => e.channel === IPC.terminalOpen)).toBe(false);
  });

  // Contract automations. Backend half: termflow TestScriptRunLifecycle, TestScriptRunNonZeroExit,
  // TestScriptRunStopAndClose.
  const CONTRACT_OUTCOMES = [
    { key: 'done', label: 'Succeeded', reason: undefined },
    { key: 'failed', label: 'Failed', reason: 'exited with status 3' },
    { key: 'cancelled', label: 'Cancelled', reason: 'stopped by you' },
  ] as const;

  for (const outcome of CONTRACT_OUTCOMES) {
    test(`contract: a script run ends ${outcome.label}`, async ({ relaunch }) => {
      const script = contract('automations', `CustomScriptsService.Create#${outcome.key}`, {
        schema: customScriptSchema,
      });
      const finished = contract('automations', `ScriptRunsService.Get#${outcome.key}`, {
        schema: scriptRunSchema,
      });
      const { window: page, control } = await relaunch({
        control: [
          { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
          {
            channel: IPC.terminalClaim,
            error: { code: 'E_CONTRACT', message: 'terminal is not waiting for a window' },
          },
          {
            channel: IPC.scriptRunsResolveDir,
            response: { ...DIR, path: finished.cwd },
          },
          { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
          { channel: IPC.customScriptsList, response: { collections: [], scripts: [script] } },
        ],
      });
      await modeTab(page).click();
      await page.locator(`[data-testid="script-${script.id}"] [data-testid="script-play"]`).click();
      let terminalId = '';
      await expect
        .poll(() => {
          const e = control.log().find((x) => x.channel === IPC.terminalOpen);
          terminalId = (e?.args as { terminalId?: string } | undefined)?.terminalId ?? '';
          return terminalId;
        })
        .not.toBe('');

      const times = { createdAt: 1_000, startedAt: 1_000 };
      await emitComplete(page, IPC.scriptRunsChanged, {
        ...finished,
        ...times,
        terminalId,
        state: 'running',
        outcome: null,
        finishedAt: null,
      });
      await expect(page.locator('[data-testid="status-ops"]')).toHaveText('1');
      await emitComplete(page, IPC.scriptRunsChanged, {
        ...finished,
        ...times,
        terminalId,
        finishedAt: 4_000,
      });
      await expect(page.locator('[data-testid="status-ops"]')).toHaveCount(0);
      await expect(
        page.locator('[data-testid="script-run-strip"] [data-testid="run-status"]'),
      ).toHaveText(outcome.label);
      if (outcome.reason) {
        await expect(
          page.locator('[data-testid="script-run-outcome"] [data-testid="run-outcome-reason"]'),
        ).toHaveText(outcome.reason);
      }
    });
  }
}
