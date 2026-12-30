import { expect, type Locator, type Page } from '@playwright/test';
import type { MobileServer } from './mockServer';

/** The hook event of a session on the oauth-login worktree asking for permission. */
export const ASK = {
  terminalId: 'term-9ab0',
  event: 'Notification',
  sessionId: 'claude-9ab0',
  cwd: '',
  toolName: '',
  toolUseId: '',
  notificationType: 'permission_prompt',
  message: 'Run the migration?',
  source: '',
  reason: '',
  lastAssistantMessage: '',
  agentId: '',
  background: 0,
};

/** The session row whose agent asks. */
export const asking = (page: Page) =>
  page.locator('[data-testid="plan-session"][data-kind="input"]');

/** Emits the question until `item` shows. */
export const waitForQuestion = (server: MobileServer, item: Locator) =>
  expect(async () => {
    server.emit('kira:agent:event', ASK);
    await expect(item).toBeVisible({ timeout: 500 });
  }).toPass();
