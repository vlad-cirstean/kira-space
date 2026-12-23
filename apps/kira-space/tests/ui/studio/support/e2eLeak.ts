import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { webPage } from '@workbench/testing/ui/driver/web';

async function surfaces(page: UiPage, logs: readonly string[]): Promise<Record<string, string>> {
  const dom = await webPage(page).evaluate(() => ({
    body: document.body.innerText,
    inputs: [...document.querySelectorAll('input, textarea')]
      .map((el) => (el as HTMLInputElement).value)
      .join('\n'),
    local: JSON.stringify({ ...localStorage }),
    session: JSON.stringify({ ...sessionStorage }),
  }));
  return { ...dom, console: logs.join('\n') };
}

/** Fails when value shows in body text, input values, storage or console lines. */
export async function expectNoLeak(
  page: UiPage,
  value: string,
  logs: readonly string[],
): Promise<void> {
  expect(value, 'leak check needs a value').not.toBe('');
  const forms = [value, JSON.stringify(value).slice(1, -1)];
  for (const [where, text] of Object.entries(await surfaces(page, logs))) {
    for (const form of forms) {
      expect(text.includes(form), `${where} holds the typed value`).toBe(false);
    }
  }
}
