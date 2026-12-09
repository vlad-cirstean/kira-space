import { expect, type Locator, type Page } from '@playwright/test';
import type { PromptKind, RoutedPrompt } from '@shared/domain/prompts';
import { CHANNEL } from '@shared/protocol/events';
import { emitWailsEvent } from './mockRuntime';

/** One routed prompt as the Go router pushes it; the suite's window key is `main`. */
export function routed(
  kind: PromptKind,
  ref: string,
  over: Partial<RoutedPrompt> = {},
): RoutedPrompt {
  return {
    id: `${kind}:${ref}`,
    kind,
    ref,
    origin: '',
    title: `${kind} ${ref}`,
    createdAt: 1,
    target: 'main',
    ...over,
  };
}

/** Pushes the router's whole prompt list (kira:prompts:changed). */
export function emitPrompts(page: Page, list: RoutedPrompt[]): Promise<void> {
  return emitWailsEvent(page, CHANNEL.promptsChanged, list);
}

/** Pushes one prompt and returns its confirm dialog once visible. */
export async function showConfirmDialog(page: Page, entry: RoutedPrompt): Promise<Locator> {
  await emitPrompts(page, [entry]);
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  return dialog;
}
