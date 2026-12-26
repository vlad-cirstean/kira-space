import type { Page } from '@playwright/test';
import { captureCrop, captureWindow } from '@workbench/testing/screenshots/app';
import { capturePhone } from '@workbench/testing/screenshots/phone';
import {
  SHOT_CAPTURE,
  type ShotCapture,
  type ShotId,
} from '../../../../../site/src/data/shotCapture';

/** Captures one shot the way `site/src/data/shotCapture.ts` lists it. */
export async function shoot(
  page: Page,
  id: ShotId,
  consoleErrors: readonly string[],
): Promise<void> {
  const capture: ShotCapture = SHOT_CAPTURE[id];
  if (capture.kind === 'window') {
    await captureWindow(page, id, consoleErrors);
    return;
  }
  if (capture.kind === 'phone') {
    await capturePhone(page, { id, consoleErrors });
    return;
  }
  await captureCrop(page, {
    id,
    kind: capture.kind,
    selector: capture.selector,
    padding: capture.padding,
    top: capture.kind === 'region' ? capture.top : undefined,
    bottom: capture.kind === 'region' ? capture.bottom : undefined,
    consoleErrors,
  });
}
