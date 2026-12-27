import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

export type ModuleMode = 'ade' | 'automations' | 'git' | 'studio' | 'api' | 'docker';

// One testid per module, on screen only once the module's panel (Agents: full view) has mounted.
const READY: Record<ModuleMode, string> = {
  ade: 'ade-shell',
  automations: 'automations-panel',
  git: 'toggle-search',
  studio: 'toggle-search',
  api: 'toggle-search',
  docker: 'docker-panel',
};

export async function switchModule(page: UiPage, mode: ModuleMode): Promise<void> {
  const tab = page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);
  await tab.click();
  await expect(tab).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator(`[data-testid="${READY[mode]}"]`).first()).toBeVisible();
}

/** Leaves `back` for `away` and returns, so every surface of `back` remounts. */
export async function roundTrip(page: UiPage, away: ModuleMode, back: ModuleMode): Promise<void> {
  await switchModule(page, away);
  await switchModule(page, back);
}
