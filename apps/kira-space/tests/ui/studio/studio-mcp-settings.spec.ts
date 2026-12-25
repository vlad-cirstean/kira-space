import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openSettings } from './support/settings';

const CHILDREN = ['connections', 'scripts', 'exec', 'variables'] as const;

const blocks: Record<string, string> = {
  'Studio MCP': 'settings-db-mcp-enabled',
  'Studio MCP connections': 'db-mcp-connections-empty',
  'Studio MCP scripts': 'db-mcp-scripts-empty',
  'Studio MCP exec': 'settings-db-mcp-exec-unknown-field',
  'Studio MCP variables': 'settings-kept-retention',
};

test('Studio MCP settings: nav shows the parent and four children, each section its own block', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.dbMcpExecTools, response: contract<unknown>('dbmcp-exec', 'cliList') },
    ],
  });
  await openSettings(page);
  const nav = (id: string) => page.locator(`[data-testid="settings-section-${id}"]`);

  await expect(nav('Studio MCP')).toHaveText('Studio MCP');
  await expect(nav(['Database', 'MCP'].join(' '))).toHaveCount(0);
  for (const [child, label] of [
    ['connections', 'Connections'],
    ['scripts', 'Scripts'],
    ['exec', 'Exec'],
    ['variables', 'Temporary variables'],
  ] as const) {
    await expect(nav(`Studio MCP ${child}`)).toHaveText(label);
    await expect(nav(`Studio MCP ${child}`)).toHaveCSS('padding-left', '16px');
  }
  await expect(nav('Studio MCP')).toHaveCSS('padding-left', '8px');

  for (const section of ['Studio MCP', ...CHILDREN.map((c) => `Studio MCP ${c}`)]) {
    await nav(section).click();
    for (const [other, testid] of Object.entries(blocks)) {
      const block = page.locator(`[data-testid="${testid}"]`);
      if (other === section) await expect(block).toBeVisible();
      else await expect(block).toBeHidden();
    }
  }
});
