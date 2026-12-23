import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';

// Shared steps of the settings-llm-prompts specs (Settings > Prompts).

export const promptRow = (page: UiPage, id: string): UiLocator =>
  page.locator(`[data-testid="llm-prompt-row"][data-id="${id}"]`);

export const promptBadges = (page: UiPage, id: string): UiLocator =>
  promptRow(page, id).locator('[data-testid="llm-prompt-badge"]');

export const promptEditor = (page: UiPage): UiLocator =>
  page.locator('[data-testid="llm-prompt-editor"]');

/** Monaco virtualises lines: the full text is read from the host's debug attribute. */
export async function promptEditorText(host: UiLocator): Promise<string> {
  const root = host.locator(part('editor-host'));
  await expect(root).toHaveAttribute('data-kira-editor-text', /^[\s\S]*$/);
  return (await root.getAttribute('data-kira-editor-text')) ?? '';
}

/** Replaces the selected prompt's text in the editor. */
export async function typeDraft(page: UiPage, text: string): Promise<void> {
  const host = promptEditor(page);
  await host.locator(part('editor-lines')).click();
  // The UI test pages report macOS, so Select All is Cmd+A.
  await page.keyboard.press('Meta+a');
  await page.keyboard.insertText(text);
  await expect.poll(() => promptEditorText(host)).toBe(text);
}

/** A Preview answer for one request: `text` undefined matches the call with no draft. */
export function previewAnswer(
  channel: string,
  id: string,
  text: string | undefined,
  response: unknown,
) {
  return { channel, args: text === undefined ? { id } : { id, text }, response };
}
