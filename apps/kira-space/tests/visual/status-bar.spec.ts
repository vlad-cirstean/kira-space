import { expect, look, test } from '../ui/fixtures';
import { adeV2Control, FIXED_NOW } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';
import { emitWailsEvent } from '../ui/support/mockRuntime';

// The status bar with running agents, a running op, an update and metrics.
const RUN = {
  id: 'run-1',
  scriptId: 's1',
  scriptName: 'Review diff',
  color: 'none',
  kind: 'script',
  trigger: 'manual',
  state: 'running',
  terminalId: '',
  cwd: '/tmp/work',
  command: '',
  outcome: null,
  createdAt: 1_000,
  startedAt: 1_000,
  finishedAt: null,
  params: [],
  model: '',
  sessionId: '',
  provider: '',
  prompt: '',
  tools: { tools: [], allowedTools: [], mcpServers: [] },
  resumedFrom: '',
  resumable: false,
  taskId: '',
  taskTitle: '',
  branchId: '',
  branchLabel: '',
};

async function boot(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const app = await relaunch({
    control: adeV2Control([
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      { channel: IPC.scriptRunsList, response: [RUN] },
      {
        channel: IPC.updateStatus,
        response: {
          updateAvailable: true,
          currentVersion: '1.2.0',
          targetVersion: '1.3.0',
          newestVersion: '1.3.0',
          installLogPath: '/tmp/kira-space-update.log',
        },
      },
    ]),
    clockTime: FIXED_NOW,
  });
  await emitWailsEvent(app.window, IPC.appMetrics, {
    cpuPercent: 3.4,
    memoryBytes: 512 * 1024 * 1024,
    logicalCPUs: 8,
    processCount: 14,
    app: { cpuPercent: 1.4, memoryBytes: 300 * 1024 * 1024, processCount: 6 },
    agents: { cpuPercent: 2, memoryBytes: 212 * 1024 * 1024, processCount: 8 },
    scripts: { cpuPercent: 0, memoryBytes: 0, processCount: 0 },
  });
  await app.window.setViewportSize({ width: 1400, height: 900 });
  await expect(app.window.locator('[data-testid="status-agents"]')).toBeVisible();
  await expect(app.window.locator('[data-testid="status-ops"]')).toBeVisible();
  await expect(app.window.locator('[data-testid="update-available"]')).toBeVisible();
  await expect(app.window.locator('[data-testid="app-metrics"]')).toBeVisible();
  return app.window;
}

test('status bar with agents, ops, update and metrics', async ({ relaunch }) => {
  const window = await boot(relaunch);
  await look(window.locator('[data-testid="status-bar"]'), 'status-bar.png');
});
