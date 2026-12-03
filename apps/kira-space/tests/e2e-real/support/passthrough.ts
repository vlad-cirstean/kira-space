import type { Page, Route } from '@playwright/test';
import { CHANNEL_TO_FQN } from '../../ui/support/mockRuntime';

// Server mode has no dialogs (`FilesService.ChooseSave`/`ChooseOpen` answer a real HTTP 422, "file
// dialogs not available in server mode"); a spec that needs one stubs exactly that method.
const FQN_BY_SHORT_NAME: Readonly<Record<string, string>> = Object.freeze(
  Object.fromEntries(
    Object.values(CHANNEL_TO_FQN).map((fqn) => [fqn.split('.').slice(-2).join('.'), fqn]),
  ),
);

export interface FakeCall {
  /** Answered verbatim as the bound call's JSON response (HTTP 200) when `error` is unset. */
  response?: unknown;
  /** Answered as a real bound-call error (HTTP 422) — the shape transport_http.go writes. */
  error?: { code: string; message: string };
}

/** Keyed by the short "Service.Method" name (e.g. `"FilesService.ChooseSave"`), matching how
 *  P57-e2e-revisit.md §3.6/§8 name them — not the full FQN the wire actually carries. */
export type PassthroughFakes = Readonly<Record<string, FakeCall>>;

interface CallRequestBody {
  object: number;
  method: number;
  args?: {
    'call-id': string;
    methodName?: string;
    args?: unknown[];
  };
}

function runtimeErrorBody(code: string, message: string): string {
  return JSON.stringify({
    kind: 'RuntimeError',
    message: JSON.stringify({ code, message }),
    cause: { code, message },
  });
}

/**
 * Installs the one route this tier needs: `/wails/runtime` defaults to `route.continue()` — the
 * real backend answers — except for methods named in `fakes` (short "Service.Method" names), which
 * are answered locally instead.
 */
export async function installPassthrough(page: Page, fakes: PassthroughFakes = {}): Promise<void> {
  const fakesByFqn = new Map<string, FakeCall>();
  for (const [shortName, fake] of Object.entries(fakes)) {
    const fqn = FQN_BY_SHORT_NAME[shortName];
    if (!fqn) {
      throw new Error(`installPassthrough: unknown method "${shortName}" — not in CHANNEL_TO_FQN`);
    }
    fakesByFqn.set(fqn, fake);
  }

  await page.route('**/wails/runtime', async (route: Route) => {
    const request = route.request();
    if (request.method() !== 'POST') {
      await route.continue();
      return;
    }

    const body = JSON.parse(request.postData() ?? '{}') as CallRequestBody;
    const methodName = body.args?.methodName;
    const fake = methodName ? fakesByFqn.get(methodName) : undefined;
    if (!fake) {
      await route.continue();
      return;
    }

    if (fake.error) {
      await route.fulfill({
        status: 422,
        contentType: 'application/json',
        body: runtimeErrorBody(fake.error.code, fake.error.message),
      });
      return;
    }
    const responseBody = fake.response === undefined ? 'null' : JSON.stringify(fake.response);
    await route.fulfill({ status: 200, contentType: 'application/json', body: responseBody });
  });
}
