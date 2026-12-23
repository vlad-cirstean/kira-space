import { expect } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../../ui/fixtures';
import { httpResponse, openHttpModeAndNewRequest } from '../../ui/studio/support/apiMode';
import { IPC } from '../../ui/support/ipcChannels';

// The Api module's visual snapshot, so a Tailwind change cannot break it silently.

const RESPONSE = httpResponse({
  headers: [
    { name: 'content-type', value: 'application/json' },
    { name: 'x-request-id', value: 'req-abc123' },
  ],
  body: '{\n  "id": 1,\n  "name": "Ada Lovelace",\n  "active": true\n}',
  bodyBytes: 58,
  elapsedMs: 42,
  finalUrl: 'https://api.example.com/v1/users/1',
});

const CONTROL: ControlSnapshot[] = [{ channel: IPC.httpSend, response: RESPONSE }];

test('HTTP request view at rest, with a sent response (P117)', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await openHttpModeAndNewRequest(page);
  await page.fill('[data-testid="http-url"]', 'https://api.example.com/v1/users/1');
  await page.click('[data-testid="http-send"]');

  await expect(page.locator('[data-testid="http-status"]')).toHaveText('200 OK');
  await expect(page.locator('[data-testid="http-request-view"]')).toHaveScreenshot(
    'http-request-view-at-rest.png',
  );
});
