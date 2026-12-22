/** `expect` for UI support files and scenarios. Web runs keep Playwright's own object. */
import { expect as playwrightExpect } from '@playwright/test';
import type { UiExpect } from '@workbench/testing/ui/driver/api';

export const expect = playwrightExpect as unknown as UiExpect;
