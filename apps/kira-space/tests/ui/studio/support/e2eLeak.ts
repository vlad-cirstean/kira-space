import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { MarkNode } from '@workbench/testing/ui/driver/host';
import { otherDriver, webPage } from '@workbench/testing/ui/driver/web';

/** What a driver without a DOM draws: every text, and every input's own value. */
function drawn(mark: MarkNode, body: string[], inputs: string[]): void {
  if (mark.value !== undefined) inputs.push(mark.value);
  for (const child of mark.children ?? []) {
    if ('n' in child) drawn(child, body, inputs);
    else body.push(child.text);
  }
}

async function surfaces(page: UiPage, logs: readonly string[]): Promise<Record<string, string>> {
  const driver = otherDriver(page);
  if (driver) {
    const body: string[] = [];
    const inputs: string[] = [];
    drawn(await driver.markTree(null), body, inputs);
    return {
      body: body.join('\n'),
      inputs: inputs.join('\n'),
      local: JSON.stringify(await driver.storedItems()),
      console: logs.join('\n'),
    };
  }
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
