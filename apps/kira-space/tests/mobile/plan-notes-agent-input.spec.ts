import { expect, test } from './fixtures';

// Step-move notes become the next agent's prompt, so the phone offers and sends them only when
// the device may reply to agents (the server answers 403 otherwise).

const t = (id: string) => `[data-testid="${id}"]`;

const stepBodies = (server: {
  state: { requests: { method: string; path: string; body?: string }[] };
}) =>
  server.state.requests
    .filter((r) => r.method === 'POST' && r.path === '/api/ade/tasks/step')
    .map((r) => JSON.parse(r.body ?? '{}') as { notes?: string });

for (const agentInput of [false, true]) {
  test(`a step move ${agentInput ? 'carries' : 'omits'} notes when agent input is ${agentInput ? 'on' : 'off'}`, async ({
    page,
    server,
    app,
  }) => {
    server.state.auth = 'ok';
    server.state.permissions = { write: true, agentInput };
    await app();
    await page.locator(t('tab-plan')).click();
    const card = page
      .locator(t('plan-task'))
      .filter({ hasText: 'Cart total test fails intermittently' });
    await card.locator('button').first().click();
    await card.locator(t('plan-step-next')).click();
    await expect(page.locator(t('confirm-dialog'))).toBeVisible();
    const field = page.locator(t('plan-step-notes'));
    if (agentInput) {
      await field.fill('  Check the empty state.  ');
    } else {
      await expect(field).toHaveCount(0);
    }
    await page.locator(t('confirm-yes')).click();
    await expect.poll(() => stepBodies(server).length).toBe(1);
    expect(stepBodies(server)[0]?.notes).toBe(agentInput ? 'Check the empty state.' : undefined);
  });
}
