// Settings panes no other look state draws, fed by the UI specs' contracts. No committed picture.
import type { ContractJson } from '@workbench/testing/ui/contract';
import { expect, look, test, type UiPage } from '../ui/fixtures';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';
import { emitWailsEvent } from '../ui/support/mockRuntime';

const t = (id: string) => `[data-testid="${id}"]`;

async function openPane(page: UiPage, section: string): Promise<void> {
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t(`settings-section-${section}`)).click();
}

test('settings: CLI tools', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.cliTools,
        response: contract('space-cli-tools', 'GitHostService.Tools#not-installed'),
      },
    ],
  });
  await openPane(page, 'CLI tools');
  await expect(page.locator(t('cli-tool-status-azure'))).toHaveText('Not installed');
  await look(page.locator(t('settings-dialog')), 'settings-cli-tools.png', { picture: false });
});

test('settings: File types', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.fileHandlersStatus,
        response: contract('file-handlers', 'FileHandlersService.Status#before'),
      },
    ],
  });
  await openPane(page, 'File types');
  await expect(page.locator('[data-testid^="file-types-switch-"]').first()).toBeVisible();
  await look(page.locator(t('settings-dialog')), 'settings-file-types.png', { picture: false });
});

test('settings: File types with a failed status', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.fileHandlersStatus,
        error: { code: 'internal', message: 'the file handler registry did not answer' },
      },
    ],
  });
  await openPane(page, 'File types');
  await expect(page.locator(t('file-types-load-error'))).toBeVisible();
  await look(page.locator(t('settings-dialog')), 'settings-file-types-error.png', {
    picture: false,
  });
});

test('settings: About', async ({ relaunch }) => {
  const about = contract<{ appVersion: string; repoUrl: string }>(
    'settings-about',
    'AppService.Info#about',
  );
  const info = { ...about, go: 'go1.0', wails: 'v3.0.0', kiraHome: '/home/u/.kira-space' };
  const { window: page } = await relaunch({
    control: [{ channel: IPC.appInfo, response: info }],
  });
  await openPane(page, 'About');
  await expect(page.locator(t('settings-about-version'))).toHaveText(about.appVersion);
  await look(page.locator(t('settings-dialog')), 'settings-about.png', { picture: false });
});

const connectedHosts = contract('hosts', 'HostsService.List#connected');
// The contract entry holds no text of its own, as in `settings-llm-prompts.spec.ts`.
const prompt = {
  ...contract<ContractJson>('llm-prompts', 'LlmPromptsService.List#entry'),
  defaultText: 'Default send-back text.',
  text: 'Default send-back text.',
};

const PANES = [
  {
    section: 'Shared config',
    control: [
      {
        channel: IPC.configSyncStatus,
        response: {
          ...contract<Record<string, unknown>>('config-sync', 'ConfigSyncService.Status'),
          url: 'https://example.com/team/kira-config.git',
          fetched: 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678',
          fetchedAt: '2026-01-01T10:00:00Z',
          appliedAt: '',
          showToast: false,
        },
      },
    ],
  },
  { section: 'Capture', control: [] },
  {
    section: 'Mobile access',
    control: [
      {
        channel: IPC.mobileStatusGet,
        response: {
          enabled: false,
          running: false,
          port: 7790,
          appUrl: '',
          agentInput: false,
          error: '',
          stopReason: '',
          stopDetail: '',
          current: {
            interface: 'en0',
            address: '192.168.1.20',
            subnet: '192.168.1.0/24',
            routerIp: '192.168.1.1',
            routerMac: 'aa:bb:cc:dd:ee:ff',
          },
          trusted: null,
          trustedAt: 0,
        },
      },
    ],
  },
  { section: 'Hosts', control: [{ channel: IPC.hostsList, response: connectedHosts }] },
  { section: 'Agent', control: [] },
  { section: 'Data', control: [] },
  { section: 'Cache', control: [] },
  { section: 'Api', control: [] },
  { section: 'Studio MCP', control: [] },
  {
    section: 'Prompts',
    control: [
      { channel: IPC.llmPromptsList, response: { prompts: [prompt], storeError: '', revision: 0 } },
    ],
  },
];

for (const { section, control } of PANES) {
  const name = section.toLowerCase().replaceAll(' ', '-');
  test(`settings: ${section} pane`, async ({ relaunch }) => {
    const { window: page } = await relaunch({ control });
    await openPane(page, section);
    await look(page.locator(t('settings-dialog')), `settings-${name}.png`, { picture: false });
  });
}
