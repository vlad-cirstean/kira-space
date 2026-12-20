import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import type { MobileServer } from './support/mockServer';
import { openPlanCard } from './support/planCard';

// Replying to an agent and taking over a run, from the waiting task's screen.

const t = (id: string) => `[data-testid="${id}"]`;

// Claude Code asks a question: a Notification hook event for the TUI session's terminal.
const ASK = {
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

const waitForQuestion = (server: MobileServer, item: Locator) =>
  expect(async () => {
    server.emit('kira:agent:event', ASK);
    await expect(item).toBeVisible({ timeout: 500 });
  }).toPass();

// The task screen of the branch the waiting session runs on.
const openWaitingTask = (page: Page, server: MobileServer) => page.goto(`${server.url}task/T_auth`);

test.describe('with agent input', () => {
  test.beforeEach(async ({ app, page, server }) => {
    server.state.auth = 'ok';
    server.state.permissions = { write: true, agentInput: true };
    server.state.agentInputGlobal = true;
    server.state.agentSessions = [
      { terminalId: 'term-9ab0', cwd: '~/kira-space-wts/web-app/oauth-login' },
    ];
    await app();
    await openWaitingTask(page, server);
  });

  test('Reply pastes the text into the waiting session', async ({ page, server }) => {
    const item = page.locator(t('task-needs')).filter({ hasText: 'waiting for your answer' });
    await waitForQuestion(server, item);
    await item.locator(t('needs-reply')).click();
    await page.locator(t('reply-input')).fill('yes, run it');
    await page.locator(t('reply-send')).click();
    await expect(page.locator(t('reply-sheet'))).toHaveCount(0);
    const sent = server.state.requests.filter((r) => r.path === '/api/agent/sessions/9ab0/send');
    expect(sent).toHaveLength(1);
    expect(JSON.parse(sent[0]?.body ?? '{}')).toEqual({ message: 'yes, run it' });
    expect(sent[0]?.key).not.toBe('');
    await expect(item.locator(t('needs-terminal'))).toBeVisible();
  });

  test('the plan row keeps the question chip plain and the task screen keeps Reply', async ({
    page,
    server,
  }) => {
    const row = page.locator(`${t('plan-task')}[data-task-id="T_auth"]`);
    await page.locator(t('tab-plan')).click();
    await expect(async () => {
      server.emit('kira:agent:event', ASK);
      await expect(row.locator(`${t('ade-task-status')}[data-kind="question"]`)).toBeVisible({
        timeout: 500,
      });
    }).toPass();
    await expect(row.locator(`${t('ade-task-status')}[data-kind="question"]`)).not.toHaveJSProperty(
      'tagName',
      'BUTTON',
    );
    await row.locator(t('plan-task-link')).click();
    const item = page.locator(t('task-needs')).filter({ hasText: 'waiting for your answer' });
    await waitForQuestion(server, item);
    await expect(item.locator(t('needs-reply'))).toBeVisible();
  });

  test('closing a reply with text asks before discarding it', async ({ page, server }) => {
    const item = page.locator(t('task-needs')).filter({ hasText: 'waiting for your answer' });
    await waitForQuestion(server, item);
    await item.locator(t('needs-reply')).click();
    await page.locator(t('reply-input')).fill('yes, run it');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog', { name: 'Discard unsaved edits' })).toBeVisible();
    await expect(page.locator(t('reply-sheet'))).toBeVisible();
  });
});

test('without agent input a waiting agent shows the hint, not Reply', async ({
  page,
  server,
  app,
}) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.agentSessions = [
    { terminalId: 'term-9ab0', cwd: '~/kira-space-wts/web-app/oauth-login' },
  ];
  await app();
  await openWaitingTask(page, server);
  await waitForQuestion(
    server,
    page.locator(t('task-needs')).filter({ hasText: 'waiting for your answer' }),
  );
  await expect(
    page
      .locator(`${t('task-screen')} ${t('permission-hint')}`)
      .filter({ hasText: 'Replying to agents' }),
  ).toBeVisible();
  await expect(page.locator(t('needs-reply'))).toHaveCount(0);
});

// Contract ade-session-status, backend half: adeflow TestSessionStatusBackgroundAndUnseen. Finished
// unviewed sessions show the unseen glyph.
test('contract: a finished session nobody viewed shows the unseen glyph on its terminal button', async ({
  page,
  server,
  app,
}) => {
  const [finished] = contract<{ sessions: Record<string, unknown>[] }>(
    'ade-session-status',
    'AdeTaskService.Sessions#unseen',
  ).sessions;
  const sessions = readFileSync(resolve(__dirname, '../fixtures/ade-v2/sessions.json'), 'utf8');
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: true };
  server.state.agentInputGlobal = true;
  server.state.replies.sessions = {
    sessions: [
      ...(JSON.parse(sessions) as { sessions: Record<string, unknown>[] }).sessions,
      { ...finished, id: 'ss01', terminalId: 'term-ss01', taskId: 'T_cart', branchId: 'b_cart' },
    ],
  };
  await app();
  const card = await openPlanCard(page);
  const terminal = card.locator(t('plan-terminal'));
  await expect(terminal).toHaveCount(1);
  await expect(terminal).toHaveAttribute('data-activity', 'unseen');
  await expect(terminal.locator('[data-activity="unseen"]')).toBeVisible();
});
