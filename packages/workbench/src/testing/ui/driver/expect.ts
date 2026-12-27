/** `expect` for UI specs, support files and scenarios. The GPUI fixtures swap in the driver's for
 * the whole run; the phone's keeps Playwright's own. The binding is live: importers call what it
 * holds. */
import { expect as playwrightExpect } from '@playwright/test';
import type { UiExpect } from '@workbench/testing/ui/driver/api';

export let expect = playwrightExpect as unknown as UiExpect;

export function selectExpect(next: UiExpect): void {
  expect = next;
}
