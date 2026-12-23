/** `expect` for UI specs, support files and scenarios. A web run keeps Playwright's own object; the
 * GPUI fixtures swap it for the whole run. The binding is live: importers call what it holds. */
import { expect as playwrightExpect } from '@playwright/test';
import type { UiExpect } from '@workbench/testing/ui/driver/api';

export let expect = playwrightExpect as unknown as UiExpect;

export function selectExpect(next: UiExpect): void {
  expect = next;
}
