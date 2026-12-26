// Settings panes no other look state draws, fed by the UI specs' contracts. No committed picture.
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
