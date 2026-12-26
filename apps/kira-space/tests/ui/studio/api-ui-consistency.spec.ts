import { otherDriver } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../../ipc/support/types';
import {
  codicon,
  expect,
  part,
  apiTest as test,
  type UiLocator,
  type UiPage,
  style as uiStyle,
  webEval,
} from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { drawnPixels, tokenRgb } from '../support/twoDrivers';
import { withGrpcHistory } from './grpcHistory';
import {
  grpcTab,
  httpResponse,
  modeTab,
  openHttpModeAndNewRequest,
  savedHttpRequest,
  UNARY_SCHEMA,
} from './support/apiMode';
import { stableBoundingBox } from './support/editorText';

// Guards three restyle regressions: a de-duplicated affordance, an HTML-validity fix, a control's
// enabled state tracking data.

const NOW = '2026-01-01T00:00:00.000Z';
const TREE = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders API',
      sortOrder: 0,
      createdAt: NOW,
      updatedAt: NOW,
      file: '/home/test/api/collection.json',
      environment: 'active',
    },
  ],
  items: [
    {
      id: 'item-1',
      collectionId: 'col-1',
      parentId: null,
      kind: 'request',
      name: 'Health check',
      sortOrder: 0,
      method: 'GET',
      url: 'https://api.example.com/healthz',
      createdAt: NOW,
      updatedAt: NOW,
      protocol: 'http',
    },
  ],
};

test('collections empty state has no duplicate action buttons (D6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await modeTab(page, 'api').click();

  const empty = page.locator(
    '[data-testid="new-collection-empty"], [data-testid="import-collection-empty"], [data-testid="new-request-empty"]',
  );
  await expect(empty).toHaveCount(0);
  await expect(page.locator('[data-testid="new-request"]')).toBeVisible();
  await expect(page.locator('[data-testid="new-collection"]')).toBeVisible();
  await expect(page.locator('[data-testid="import-collection"]')).toHaveCount(0);
  for (const id of ['new-request', 'new-collection']) {
    await expect(page.locator(`[data-testid="${id}"]`)).toHaveAttribute(
      'data-variant',
      /^(?!dialog)/,
    );
  }
  await expect(
    page.locator(`${part('side-empty')} [data-slot="button"][data-variant^="dialog"]`),
  ).toHaveCount(0);
});

const GRPC_HISTORY_ENTRY = {
  id: 'call-1',
  itemId: null,
  tabId: 'tab-grpc-1',
  calledAt: '2026-01-01T00:00:00.000Z',
  target: 'demo.example.com:443',
  method: 'demo.Echo/SayHello',
  streaming: 'unary',
  environment: '',
  code: 0,
  codeName: 'OK',
  statusMessage: '',
  elapsedMs: 5,
  messageCount: 1,
  messageBytes: 20,
  storedBytes: 20,
};

test('gRPC history row delete control is not nested inside a button (F20)', async ({
  relaunch,
}) => {
  const scope = { itemId: '', tabId: 'tab-grpc-1' };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [grpcTab({})] },
    { channel: IPC.grpcHistoryList, args: scope, response: [GRPC_HISTORY_ENTRY] },
  ];
  const { window: page } = await relaunch({ control: withGrpcHistory(CONTROL) });

  const row = page.locator('[data-testid="grpc-history-row"]');
  await expect(row).toHaveCount(1);
  const deleteBtn = row.locator('[data-testid="grpc-history-delete"]');
  await expect(deleteBtn).toBeVisible();
  // The delete control must never descend from a `<button>`: nested buttons are invalid HTML the
  // parser hoists out.
  await expect(page.getByRole('button').locator('[data-testid="grpc-history-delete"]')).toHaveCount(
    0,
  );
});

test('gRPC history Clear tracks whether there is anything to clear (D12)', async ({ relaunch }) => {
  const scope = { itemId: '', tabId: 'tab-grpc-1' };

  // A live call is answered so the response section renders though history is empty (same
  // `hasResult || hasHistory` gate as the HTTP pane).
  const empty = await relaunch({
    control: [
      {
        channel: IPC.tabsList,
        response: [
          grpcTab({ target: 'demo.example.com:443', service: 'demo.Echo', method: 'SayHello' }),
        ],
      },
      // A restored tab with no target never triggers loadSchema's watch (early return), so Call
      // stays disabled; see grpc-request.spec.ts.
      { channel: IPC.grpcDescribe, response: UNARY_SCHEMA },
      {
        channel: IPC.grpcCall,
        response: {
          code: 0,
          codeName: 'OK',
          statusMessage: '',
          elapsedMs: 3,
          header: [],
          trailer: [],
          messageCount: 1,
          messageBytes: 10,
          messages: [{ seq: 0, json: '{}', wireBytes: 10, offsetMs: 0 }],
        },
      },
      { channel: IPC.grpcHistoryList, args: scope, response: [] },
    ],
  });
  await empty.window.click('[data-testid="grpc-call"]');
  await empty.window.click('[data-testid="grpc-response-pane-history"]');
  await expect(empty.window.locator('[data-testid="grpc-history-clear"]')).toBeDisabled();

  const withEntries = await relaunch({
    control: [
      { channel: IPC.tabsList, response: [grpcTab({})] },
      { channel: IPC.grpcHistoryList, args: scope, response: [GRPC_HISTORY_ENTRY] },
    ],
  });
  await expect(withEntries.window.locator('[data-testid="grpc-history-clear"]')).toBeEnabled();
});

test('a disabled Call button dims via opacity, not an unreadable label on a full-strength fill (D3)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.tabsList, response: [grpcTab({})] }],
  });

  const call = page.locator('[data-testid="grpc-call"]');
  await expect(call).toBeDisabled();
  const color = await uiStyle(call, 'color');
  const opacity = await uiStyle(call, 'opacity');
  // rgb(99, 99, 107) is --kira-fg-disabled, the full-accent-fill defect; the label stays
  // --kira-accent-fg and the control dims via opacity.
  expect(color).not.toBe('rgb(99, 99, 107)');
  expect(Number.parseFloat(opacity)).toBeLessThan(1);
});

test('a freshly opened request tab shows the response pane switcher before any send (D1)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await openHttpModeAndNewRequest(page);

  await expect(page.locator('[data-testid="http-response-pane-toggle"]')).toBeVisible();

  await page.click('[data-testid="http-response-pane-headers"]');
  const headers = page.locator('[data-testid="http-response-headers"]');
  await expect(headers).toHaveText('Send a request to see the response');
});

test('the body-mode segmented control has a JSON segment (D6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await openHttpModeAndNewRequest(page);
  await page.click('[data-testid="http-request-pane-body"]');

  await page.click('[data-testid="http-body-mode-json"]');
  await expect(page.locator('[data-testid="http-body-mode-json"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(page.locator('[data-testid="http-request-pane-body"]')).toHaveText('Body (JSON)');
});

function httpRequestTab(
  id: string,
  order: number,
  active: boolean,
  state: Record<string, unknown>,
): Record<string, unknown> {
  return {
    id,
    connectionId: null,
    path: 'request',
    kind: 'http-request',
    order,
    active,
    state: {
      ...savedHttpRequest(''),
      itemId: null,
      name: '',
      environment: 'active',
      requestPane: 'body',
      responsePane: 'body',
      responseView: 'pretty',
      requestPaneHeight: 0,
      ...state,
    },
    workspaceId: null,
  };
}

test('a request tab with a body shows a tab-strip badge; one with none does not (D8)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-has-body', 0, true, { bodyMode: 'raw', body: 'hello' }),
        httpRequestTab('tab-no-body', 1, false, { bodyMode: 'none' }),
      ],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();
  const withBody = page.locator('[data-testid="tab"][data-tab-id="tab-has-body"]');
  const withoutBody = page.locator('[data-testid="tab"][data-tab-id="tab-no-body"]');
  await expect(withBody.locator('[data-testid="tab-badge"]')).toHaveCount(1);
  await expect(withoutBody.locator('[data-testid="tab-badge"]')).toHaveCount(0);
});

const P15B_ENV = {
  id: 'env-p15b',
  name: 'Prod',
  file: 'prod.environment.yaml',
  sortOrder: 0,
  isActive: true,
  description: '',
  color: 'none',
};
const P15B_BASE_URL_VAR = {
  id: 'var-base-url',
  scope: 'environment',
  ownerId: 'env-p15b',
  name: 'base_url',
  value: 'api.example.com',
  isSecret: false,
  sortOrder: 0,
  description: '',
  secretSet: false,
};
const P15B_SECRET_VAR = {
  id: 'var-api-key',
  scope: 'environment',
  ownerId: 'env-p15b',
  name: 'api_key',
  value: '',
  isSecret: true,
  sortOrder: 1,
  description: '',
  secretSet: false,
};

function p15bVariableControl(): ControlSnapshot[] {
  return [
    { channel: IPC.variablesListEnvironments, response: [P15B_ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-p15b' },
      response: [P15B_BASE_URL_VAR, P15B_SECRET_VAR],
    },
  ];
}

test('the URL field: typing {{ auto-closes, and accepting a suggestion produces a clean reference', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const url = page.locator('[data-testid="http-url"]');
  await url.click();
  await url.pressSequentially('{{');
  await expect(url).toHaveValue('{{}}');

  await url.pressSequentially('b');
  await expect(url).toHaveValue('{{b}}');
  const suggestions = page.locator(`${part('completion-list')} [role="option"]`);
  await expect(suggestions.filter({ hasText: 'base_url' })).toBeVisible();

  // Accepting yields `{{base_url}}`, not `{{base_url}}}}`: auto-close interacting with accept.
  await page.keyboard.press('Tab');
  await expect(url).toHaveValue('{{base_url}}');
  await expect(suggestions).toHaveCount(0);
});

test('the URL field paints a resolved reference and an unknown one differently', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.fill('[data-testid="http-url"]', 'https://{{base_url}}/v1?missing={{not_defined}}');

  const overlay = page.locator(`${part('url-field')} ${part('highlight-overlay')}`);
  await expect(overlay.locator(part('editor-var'))).toHaveCount(1);
  await expect(overlay.locator(part('editor-var-unknown'))).toHaveCount(1);
});

test('hovering a resolved reference shows its value; hovering a secret never does', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.fill('[data-testid="http-url"]', 'https://{{base_url}}/{{api_key}}');

  const resolvedSpan = page.locator(`${part('url-field')} ${part('editor-var')}`);
  await expect(resolvedSpan).toHaveCount(1);
  const resolvedBox = await stableBoundingBox(resolvedSpan);
  await page.mouse.move(
    resolvedBox.x + resolvedBox.width / 2,
    resolvedBox.y + resolvedBox.height / 2,
  );
  const hover = page.locator('[data-testid="autocomplete-hover"]');
  await expect(hover).toBeVisible();
  await expect(hover).toContainText('api.example.com');
  await expect(hover).toContainText('Environment variable');

  await page.mouse.move(0, 0);
  await expect(hover).toHaveCount(0);

  const secretSpan = page.locator(`${part('url-field')} ${part('editor-var-secret')}`);
  await expect(secretSpan).toHaveCount(1);
  const secretBox = await secretSpan.boundingBox();
  if (!secretBox) throw new Error('secret reference span has no box');
  await page.mouse.move(secretBox.x + secretBox.width / 2, secretBox.y + secretBox.height / 2);
  await expect(hover).toBeVisible();
  await expect(hover).toContainText('Resolved when the request is sent');
  // Security: mergedValuesAndSecrets never hands a secret's value to variableCompletion.ts, so
  // plaintext never appears, nor the word "value".
  await expect(hover).not.toContainText('api_key');
});

// A resolved `{{variable}}` in the body editors must not share the JSON keys' colour
// (`--kira-syntax-property`); guards own colour, hover and completion.
async function openVariableBody(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          bodyMode: 'code',
          codeLanguage: 'json',
          code: '{\n  "base": "{{base_url}}",\n  "missing": "{{not_defined}}"\n}',
        }),
      ],
    },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const body = page.locator('[data-testid="http-request-pane"]');
  await expect(body.locator(part('editor-host'))).toBeVisible();

  const resolvedSpan = body.locator(part('editor-var'));
  const unknownSpan = body.locator(part('editor-var-unknown'));
  await expect(resolvedSpan).toHaveCount(1);
  await expect(unknownSpan).toHaveCount(1);
  return { page, body, resolvedSpan, unknownSpan };
}

test('the request body: a resolved {{variable}} hovers and completes', async ({ relaunch }) => {
  const { page, body, resolvedSpan } = await openVariableBody(relaunch);

  const resolvedBox = await stableBoundingBox(resolvedSpan);
  await page.mouse.move(
    resolvedBox.x + resolvedBox.width / 2,
    resolvedBox.y + resolvedBox.height / 2,
  );
  const hover = page.locator(part('editor-hover')).filter({ visible: true });
  await expect(hover).toBeVisible();
  await expect(hover).toContainText('api.example.com');

  await body.locator(part('editor-lines')).click();
  await page.keyboard.press('End');
  await page.keyboard.press('End');
  await page.keyboard.type('"x": "{{base');
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('base_url');
});

/** The colour of a JSON key or string Monaco paints outside its variable spans. */
const readKeyColor = (body: UiLocator): Promise<string> =>
  webEval(body, (el) => {
    for (const node of el.querySelectorAll('.view-lines span')) {
      if (
        node.classList.contains('kira-ed-var') ||
        node.classList.contains('kira-ed-var-unknown')
      ) {
        continue;
      }
      if (node.textContent?.includes('base') || node.textContent?.includes('missing')) {
        return getComputedStyle(node).color;
      }
    }
    return '';
  });

test('the request body: a resolved {{variable}} has a colour of its own', async ({ relaunch }) => {
  const { page, body, resolvedSpan, unknownSpan } = await openVariableBody(relaunch);

  // GPUI lays a tint behind the reference instead of recolouring its letters.
  if (otherDriver(page)) {
    const resolved = await uiStyle(resolvedSpan, 'background-color');
    const unknown = await uiStyle(unknownSpan, 'background-color');
    expect(resolved).not.toBe('');
    expect(unknown).not.toBe('');
    expect(resolved).not.toBe(unknown);
    return;
  }

  // Auto-retrying `toHaveCSS`, not one-shot `evaluate()`: Monaco's debounced marker pass can
  // re-render spans after mount.
  await expect(resolvedSpan).toHaveCSS('color', 'rgb(100, 190, 173)');
  await expect(unknownSpan).toHaveCSS('color', 'rgb(213, 180, 73)');
  let keyColor = '';
  await expect
    .poll(async () => {
      keyColor = await readKeyColor(body);
      return keyColor;
    })
    .not.toBe('');
  const resolvedColor = await uiStyle(resolvedSpan, 'color');
  expect(resolvedColor).not.toBe(keyColor);
});

// The `{{variable}}` hover tooltip must escape two `overflow: hidden` ancestors (`.monaco-host`,
// `.request-pane`) and use the `--kira-z-*` ladder.
test('the request body {{variable}} hover escapes the editor pane and adopts the coordinated z-index (G20 D7)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          bodyMode: 'code',
          codeLanguage: 'json',
          code: '{\n  "base": "{{base_url}}"\n}',
        }),
      ],
    },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const body = page.locator('[data-testid="http-request-pane"]');
  await expect(body.locator(part('editor-host'))).toBeVisible();

  const resolvedSpan = body.locator(part('editor-var'));
  await expect(resolvedSpan).toHaveCount(1);
  const resolvedBox = await stableBoundingBox(resolvedSpan);
  const hover = page.locator(part('editor-hover')).filter({ visible: true });
  await page.mouse.move(0, 0);
  await page.mouse.move(
    resolvedBox.x + resolvedBox.width / 2,
    resolvedBox.y + resolvedBox.height / 2,
  );
  await expect(hover).toBeVisible({ timeout: 15_000 });

  await expect(page.locator(part('app-root')).locator('[data-testid="status-bar"]')).toBeVisible();
  const [escapesRequestPane, escapesMonacoHost, escapesAppRoot, isInBody] = await Promise.all([
    body
      .locator(part('editor-hover'))
      .filter({ visible: true })
      .count()
      .then((n) => n === 0),
    page
      .locator(part('editor-host'))
      .locator(part('editor-hover'))
      .filter({ visible: true })
      .count()
      .then((n) => n === 0),
    page
      .locator(part('app-root'))
      .locator(part('editor-hover'))
      .filter({ visible: true })
      .count()
      .then((n) => n === 0),
    hover.isVisible(),
  ]);
  expect(escapesRequestPane, 'must not be a descendant of .request-pane').toBe(true);
  expect(escapesMonacoHost, 'must not be a descendant of .monaco-host').toBe(true);
  expect(escapesAppRoot, 'must not be a descendant of #app at all').toBe(true);
  expect(isInBody, 'the tooltip must still be attached under <body>').toBe(true);

  // GPUI has no z-index: a hover is drawn deferred, above every pane.
  if (otherDriver(page)) return;

  // MonacoHost's global `.monaco-hover` override sets the z-index: read the token's current value,
  // not a library literal.
  const [tooltipZIndex, expectedZIndex] = await Promise.all([
    uiStyle(hover, 'z-index'),
    uiStyle(page.locator(':root'), '--kira-z-tooltip').then((v) => v.trim()),
  ]);
  expect(tooltipZIndex).toBe(expectedZIndex);
});

test('a header-name cell suggests Content-Type, and typing Content-T then accepting does not duplicate it', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-request-pane-headers"]');
  const nameInput = page.locator('[data-testid="http-header-name"]').first();
  await nameInput.click();
  await nameInput.pressSequentially('cont');
  const suggestions = page.locator(`${part('completion-list')} [role="option"]`);
  await expect(suggestions.filter({ hasText: 'Content-Type' })).toBeVisible();
  await page.keyboard.press('Escape');
  await nameInput.fill('');

  // The default word-run tokenizer has no `-`, so accepting after `Content-T` would yield
  // `Content-Content-Type`.
  await nameInput.click();
  await nameInput.pressSequentially('Content-T');
  await expect(suggestions.filter({ hasText: 'Content-Type' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(nameInput).toHaveValue('Content-Type');
});

test('ArrowDown moves focus down a column, but not while the completion popup is navigating (D6)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          headers: [
            { name: 'Authorization', value: 'Bearer x', enabled: true, description: '' },
            { name: 'Accept', value: 'application/json', enabled: true, description: '' },
          ],
        }),
      ],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-request-pane-headers"]');
  const names = page.locator('[data-testid="http-header-name"]');
  await expect(names).toHaveCount(3);

  await names.nth(0).click();
  await page.keyboard.press('ArrowDown');
  await expect(names.nth(1)).toBeFocused();

  await names.nth(0).click();
  await names.nth(0).fill('');
  await names.nth(0).pressSequentially('cont');
  const suggestions = page.locator(`${part('completion-list')} [role="option"]`);
  await expect(suggestions.filter({ hasText: 'Content-Type' })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(names.nth(0)).toBeFocused();
  await expect(names.nth(1)).not.toBeFocused();
});

test('http-method-select and http-url report the same height (D6)', async ({ relaunch }) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const methodHeight = await page
    .locator('[data-testid="http-method-select"]')
    .boundingBox()
    .then((b) => Math.round(b?.height ?? Number.NaN));
  const urlBoxHeight = await page
    .locator(`${part('field-box')}:has([data-testid="http-url"])`)
    .boundingBox()
    .then((b) => Math.round(b?.height ?? Number.NaN));
  expect(urlBoxHeight).toBe(methodHeight);
});

/** Browser only: the `::placeholder` and elapsed caption colours are the muted token's. */
async function expectMutedOnWeb(page: UiPage): Promise<void> {
  const [placeholderColor, mutedToken] = await webEval(page, () => {
    const input = document.querySelector('[data-testid="http-url"]') as HTMLElement;
    const cs = getComputedStyle(input, '::placeholder');
    const root = getComputedStyle(document.documentElement);
    return [cs.color, root.getPropertyValue('--kira-fg-muted').trim()];
  });
  expect(placeholderColor).not.toBe('');
  const mutedRgb = await webEval(
    page,
    (hex) => {
      const probe = document.createElement('span');
      probe.style.color = hex;
      document.body.appendChild(probe);
      const rgb = getComputedStyle(probe).color;
      probe.remove();
      return rgb;
    },
    mutedToken,
  );
  expect(placeholderColor).toBe(mutedRgb);

  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-elapsed"]')).toBeVisible();
  const [dimColor, mutedElapsedRgb] = await webEval(page, () => {
    const el = document.querySelector('[data-testid="http-elapsed"]') as HTMLElement;
    const probe = document.createElement('span');
    probe.style.color = getComputedStyle(document.documentElement)
      .getPropertyValue('--kira-fg-muted')
      .trim();
    document.body.appendChild(probe);
    const rgb = getComputedStyle(probe).color;
    probe.remove();
    return [getComputedStyle(el).color, rgb];
  });
  expect(dimColor).toBe(mutedElapsedRgb);
}

test('a placeholder is muted text, and the elapsed caption is secondary (muted) text, never disabled (D8/D9)', async ({
  relaunch,
}) => {
  const RESPONSE = httpResponse({ finalUrl: 'https://api.example.com/' });
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page } = await relaunch({ control: CONTROL, pixels: true });

  if (otherDriver(page)) {
    const url = page.locator('[data-testid="http-url"]');
    await url.fill('');
    // A field's painted placeholder is no mark's colour: the picture holds it.
    await expect.poll(() => drawnPixels(page, url, '--kira-fg-muted')).toBeGreaterThan(20);
    await page.click('[data-testid="http-send"]');
    await expect(page.locator('[data-testid="http-elapsed"]')).toHaveCSS(
      'color',
      tokenRgb('--kira-fg-muted'),
    );
    return;
  }

  await expectMutedOnWeb(page);
});

test('the response find bar counts and steps through matches, and Escape clears them (D11)', async ({
  relaunch,
}) => {
  const RESPONSE_BODY = '{"id":1,"name":"Ada","note":"Ada Lovelace"}'; // "Ada" appears twice
  const RESPONSE = httpResponse({
    headers: [{ name: 'Content-Type', value: 'application/json' }],
    body: RESPONSE_BODY,
    bodyBytes: RESPONSE_BODY.length,
    elapsedMs: 10,
    finalUrl: 'https://api.example.com/users',
  });
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [httpRequestTab('tab-1', 0, true, { url: 'https://api.example.com/users' })],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  await page.click('[data-testid="http-find-toggle"]');
  await expect(page.locator('[data-testid="http-find-bar"]')).toBeVisible();

  const findBarBox = await page.locator('[data-testid="http-find-bar"]').boundingBox();
  const toolbarBox = await page.locator(`${part('response-status-row')}`).boundingBox();
  const bodyBox = await page.locator(`${part('response-body')}`).boundingBox();
  if (!findBarBox || !toolbarBox || !bodyBox) {
    throw new Error('http-find-bar, response-status-row or response-body has no bounding box');
  }
  expect(findBarBox.y).toBeGreaterThanOrEqual(toolbarBox.y + toolbarBox.height);
  expect(findBarBox.y).toBeLessThan(bodyBox.y);

  await page.fill('[data-testid="http-find-input"]', 'Ada');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 1 of 2');
  await expect(page.locator(part('editor-find-match')).first()).toBeAttached();
  await page.click('[data-testid="http-find-next"]');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 2 of 2');
  await expect(page.locator(part('editor-find-current'))).toHaveCount(1);

  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="http-find-bar"]')).toHaveCount(0);
  await expect(page.locator(part('editor-find-match'))).toHaveCount(0);
  await expect(page.locator(part('editor-find-current'))).toHaveCount(0);
});

test('find in the request body counts and paints its matches, and finds nothing on another pane', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          url: 'https://api.example.com/users',
          requestPane: 'body',
          bodyMode: 'raw',
          body: 'Ada and Ada Lovelace',
        }),
      ],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-request-find-toggle"]');
  await page.fill('[data-testid="http-find-input"]', 'Ada');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 1 of 2');
  await page.click('[data-testid="http-find-next"]');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 2 of 2');
  await expect(page.locator(part('editor-find-current'))).toHaveCount(1);

  await page.click('[data-testid="http-request-pane-params"]');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('No matches');

  await page.click('[data-testid="http-request-find-toggle"]');
  await expect(page.locator('[data-testid="http-find-bar"]')).toHaveCount(0);
});

test('filtering the response headers pane, and filtering the request headers table without losing a row’s identity (D12/D13)', async ({
  relaunch,
}) => {
  const RESPONSE = httpResponse({
    headers: [
      { name: 'Content-Type', value: 'application/json' },
      { name: 'X-Request-Id', value: 'abc123' },
      { name: 'Cache-Control', value: 'no-store' },
    ],
    body: '{}',
    bodyBytes: 2,
    finalUrl: 'https://api.example.com/users',
  });
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          url: 'https://api.example.com/users',
          headers: [
            { name: 'Authorization', value: 'Bearer x', enabled: true, description: '' },
            { name: 'Accept', value: 'application/json', enabled: true, description: '' },
            { name: 'X-Debug', value: 'on', enabled: true, description: '' },
          ],
        }),
      ],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-send"]');
  await page.click('[data-testid="http-response-pane-headers"]');
  await expect(
    page.locator('[data-testid="http-response-headers"] [data-testid="response-header-row"]'),
  ).toHaveCount(3);
  await page.fill('[data-testid="http-response-headers-filter"]', 'no-store');
  await expect(
    page.locator('[data-testid="http-response-headers"] [data-testid="response-header-row"]'),
  ).toHaveCount(1);
  await expect(page.locator('[data-testid="http-response-headers-count"]')).toHaveText(
    '1 of 3 headers',
  );
  await page.fill('[data-testid="http-response-headers-filter"]', '');

  await page.click('[data-testid="http-request-pane-headers"]');
  await page.click('[data-testid="http-field-filter-toggle"]');
  await page.fill('[data-testid="http-field-filter"]', 'Debug');
  const filteredRows = page.locator('[data-testid="http-header-row"]');
  await expect(filteredRows).toHaveCount(2); // X-Debug + the trailing blank row, never hidden
  await filteredRows.first().locator('[data-testid="http-header-value"]').fill('off');

  // Closing the toggle restores every row: the edit landed on X-Debug (real position 2), not
  // Authorization (filtered position 0).
  await page.click('[data-testid="http-field-filter-toggle"]');
  await expect(page.locator('[data-testid="http-field-filter"]')).toHaveCount(0);
  const allRows = page.locator('[data-testid="http-header-row"]');
  await expect(allRows).toHaveCount(4); // three real rows + trailing
  await expect(allRows.nth(0).locator('[data-testid="http-header-name"]')).toHaveValue(
    'Authorization',
  );
  await expect(allRows.nth(0).locator('[data-testid="http-header-value"]')).toHaveValue('Bearer x');
  await expect(allRows.nth(2).locator('[data-testid="http-header-name"]')).toHaveValue('X-Debug');
  await expect(allRows.nth(2).locator('[data-testid="http-header-value"]')).toHaveValue('off');
});

test('typing "{{base_url | " in the URL field lists the six transforms, not the variable names (D13(b))', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const url = page.locator('[data-testid="http-url"]');
  await url.click();
  await url.pressSequentially('https://{{');
  await expect(url).toHaveValue('https://{{}}');
  await url.pressSequentially('base_url | ');
  await expect(url).toHaveValue('https://{{base_url | }}');

  await page.keyboard.press('Control+Space');
  const suggestions = page.locator(`${part('completion-list')} [role="option"]`);
  await expect(suggestions).toHaveCount(6);
  await expect(suggestions.filter({ hasText: 'base_url' })).toHaveCount(0);
  await expect(suggestions.filter({ hasText: 'base64 encode' })).toBeVisible();

  await suggestions.filter({ hasText: 'base64 encode' }).click();
  await expect(url).toHaveValue('https://{{base_url | base64}}');
});

test('the URL field paints a piped reference resolved and an unrecognised transform unknown (D3 rule 4)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.fill(
    '[data-testid="http-url"]',
    'https://{{base_url | base64}}/v1?x={{base_url | nope}}',
  );

  const overlay = page.locator(`${part('url-field')} ${part('highlight-overlay')}`);
  await expect(overlay.locator(part('editor-var'))).toHaveCount(1);
  await expect(overlay.locator(part('editor-var-unknown'))).toHaveCount(1);
});

test("hovering a piped secret names the transform and shows no value (§5's UI-half security assertion)", async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    ...p15bVariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.fill('[data-testid="http-url"]', 'https://{{base_url}}/{{api_key | base64}}');

  const secretSpan = page.locator(`${part('url-field')} ${part('editor-var-secret')}`);
  await expect(secretSpan).toHaveCount(1);
  const secretBox = await secretSpan.boundingBox();
  if (!secretBox) throw new Error('secret reference span has no box');
  await page.mouse.move(secretBox.x + secretBox.width / 2, secretBox.y + secretBox.height / 2);
  const hover = page.locator('[data-testid="autocomplete-hover"]');
  await expect(hover).toBeVisible();
  await expect(hover).toContainText(
    'Secret. Resolved when the request is sent, then transformed: base64.',
  );
  await expect(hover).not.toContainText('api_key');
});

test('the method select opens an app-drawn menu, and PATCH gets its own colour, distinct from PUT (D18/D19)', async ({
  relaunch,
}) => {
  const HEALTH_REQUEST = savedHttpRequest('https://api.example.com/healthz');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE },
    { channel: IPC.collectionsGetRequest, response: HEALTH_REQUEST },
  ];
  const { window: page } = await relaunch({ control: CONTROL });
  await modeTab(page, 'api').click();
  await expect(page.locator('[data-testid="collection-row"][data-id="col-1"]')).toBeVisible();
  await page
    .locator('[data-testid="collection-row"][data-id="col-1"]')
    .locator('[data-testid="tree-twisty"]')
    .click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  const trigger = page.locator('[data-testid="http-method-select"]');
  await trigger.click();
  await expect(page.locator('[data-testid="method-menu"]')).toBeVisible();
  await expect(
    page.locator(`[data-testid="method-menu-item-GET"] ${codicon('check')}`),
  ).toHaveCount(1);

  await page.click('[data-testid="method-menu-item-PATCH"]');
  await expect(page.locator('[data-testid="method-menu"]')).toHaveCount(0);
  await expect(trigger).toHaveAttribute('data-value', 'PATCH');

  const patchColor = await uiStyle(trigger, 'color');
  await trigger.click();
  await page.click('[data-testid="method-menu-item-PUT"]');
  const putColor = await uiStyle(trigger, 'color');
  expect(putColor).not.toBe(patchColor);
});

// A method is coloured text on a neutral ground, not a tinted pill: a fill reads as a second
// control on the bordered select.
test('a method is coloured text on a neutral ground, not a tinted fill (D7)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, { method: 'POST' })] },
    ],
  });

  for (const testid of ['http-method-select', 'http-method-chip']) {
    const el = page.locator(`[data-testid="${testid}"]`);
    const color = await uiStyle(el, 'color');
    const backgroundColor = await uiStyle(el, 'background-color');
    expect(['rgba(0, 0, 0, 0)', 'rgb(39, 39, 44)']).toContain(backgroundColor);
    expect(color).not.toBe('rgba(0, 0, 0, 0)');
  }
});

const P17_TREE = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders API',
      sortOrder: 0,
      createdAt: '2026-01-01T00:00:00.000Z',
      updatedAt: '2026-01-01T00:00:00.000Z',
      file: '/home/test/api/collection.json',
      environment: '',
    },
  ],
  items: [],
};

test('Variables… on a collection row opens the Variables tab, and a second invocation activates it rather than opening a second (D16)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: P17_TREE },
    { channel: IPC.variablesListEnvironments, response: [] },
    { channel: IPC.variablesList, args: { scope: 'collection', ownerId: 'col-1' }, response: [] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });
  await modeTab(page, 'api').click();

  const row = page.locator('[data-testid="collection-row"][data-id="col-1"]');
  await expect(row).toBeVisible();
  await row.click({ button: 'right' });
  await page.click('[data-testid="menu-item-variables"]');
  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);

  await row.click({ button: 'right' });
  await page.click('[data-testid="menu-item-variables"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
});

test('the request variables panel lists the variables the request uses with their source, masks a secret, and All variables opens the Variables tab (item 8)', async ({
  relaunch,
}) => {
  const HEALTH_REQUEST = savedHttpRequest('https://api.example.com/{{region}}/{{apiKey}}');
  const ENV = {
    id: 'env-1',
    name: 'Prod',
    file: 'prod.environment.yaml',
    sortOrder: 0,
    isActive: true,
    description: '',
    color: 'none',
  };
  const ENV_VAR = {
    id: 'var-env',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'region',
    value: 'us-east',
    isSecret: false,
    sortOrder: 0,
    description: '',
    secretSet: false,
  };
  const COL_SECRET = {
    id: 'var-col-secret',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'apiKey',
    value: '',
    isSecret: true,
    sortOrder: 0,
    description: '',
    secretSet: false,
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE },
    { channel: IPC.collectionsGetRequest, response: HEALTH_REQUEST },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [ENV_VAR],
    },
    {
      channel: IPC.variablesList,
      args: { scope: 'collection', ownerId: 'col-1' },
      response: [COL_SECRET],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });
  await modeTab(page, 'api').click();
  await expect(page.locator('[data-testid="collection-row"][data-id="col-1"]')).toBeVisible();
  await page
    .locator('[data-testid="collection-row"][data-id="col-1"]')
    .locator('[data-testid="tree-twisty"]')
    .click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  await page.click('[data-testid="http-variables-overview-toggle"]');
  await expect(page.locator('[data-testid="request-variables"]')).toBeVisible();

  await expect(page.locator('[data-testid="request-var-region"]')).toHaveAttribute(
    'data-source',
    'environment',
  );
  await expect(page.locator('[data-testid="request-var-region"]')).toContainText('us-east');
  await expect(page.locator('[data-testid="request-var-apiKey"]')).toHaveAttribute(
    'data-source',
    'collection',
  );
  await expect(
    page.locator('[data-testid="request-var-apiKey"] [data-slot="masked-value"]'),
  ).toHaveCount(1);

  await page.click('[data-testid="request-variables-all"]');
  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();
});

const GRPC_P18_ENV = {
  id: 'env-p18',
  name: 'Prod',
  file: 'prod.environment.yaml',
  sortOrder: 0,
  isActive: true,
  description: '',
  color: 'none',
};
const GRPC_P18_BASE_URL_VAR = {
  id: 'var-target',
  scope: 'environment',
  ownerId: 'env-p18',
  name: 'target',
  value: 'demo.example.com:443',
  isSecret: false,
  sortOrder: 0,
  description: '',
  secretSet: false,
};

function grpcP18VariableControl(): ControlSnapshot[] {
  return [
    { channel: IPC.variablesListEnvironments, response: [GRPC_P18_ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-p18' },
      response: [GRPC_P18_BASE_URL_VAR],
    },
  ];
}

test('the gRPC target paints a resolved reference and an unknown one differently (P18 D10)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [grpcTab({ environment: 'active' })] },
    ...grpcP18VariableControl(),
  ];
  const { window: page } = await relaunch({ control: withGrpcHistory(CONTROL) });

  await page.fill('[data-testid="grpc-target"]', '{{target}}/{{not_defined}}');

  const overlay = page.locator(`${part('grpc-target-field')} ${part('highlight-overlay')}`);
  await expect(overlay.locator(part('editor-var'))).toHaveCount(1);
  await expect(overlay.locator(part('editor-var-unknown'))).toHaveCount(1);
});

test('a metadata name cell suggests grpc-timeout (P18 D12)', async ({ relaunch }) => {
  const CONTROL: ControlSnapshot[] = [{ channel: IPC.tabsList, response: [grpcTab({})] }];
  const { window: page } = await relaunch({ control: withGrpcHistory(CONTROL) });

  await page.click('[data-testid="grpc-request-pane-metadata"]');
  const nameInput = page.locator('[data-testid="grpc-metadata-name"]').first();
  await nameInput.click();
  await nameInput.pressSequentially('grpc-time');
  const suggestions = page.locator(`${part('completion-list')} [role="option"]`);
  await expect(suggestions.filter({ hasText: 'grpc-timeout' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(nameInput).toHaveValue('grpc-timeout');
});

const GRPC_ENV_COLOR_A = {
  id: 'env-a',
  name: 'Prod',
  file: 'prod.environment.yaml',
  sortOrder: 0,
  isActive: true,
  description: '',
  color: 'blue',
};
const GRPC_ENV_COLOR_B = {
  id: 'env-b',
  name: 'Staging',
  file: 'staging.environment.yaml',
  sortOrder: 1,
  isActive: false,
  description: '',
  color: 'none',
};

test('the environment select opens an app-drawn menu carrying each environment’s colour, and its closed height matches the controls beside it (P18 D19)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    { channel: IPC.variablesListEnvironments, response: [GRPC_ENV_COLOR_A, GRPC_ENV_COLOR_B] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const select = page.locator('[data-testid="api-environment-select"]');
  await expect(select).toBeVisible();
  await expect(select.locator('[data-testid="conn-dot"]')).toHaveCount(0);

  const selectHeight = await select.boundingBox().then((b) => Math.round(b?.height ?? Number.NaN));
  const urlBoxHeight = await page
    .locator(`${part('field-box')}:has([data-testid="http-url"])`)
    .boundingBox()
    .then((b) => Math.round(b?.height ?? Number.NaN));
  expect(selectHeight).toBe(urlBoxHeight);

  await select.click();
  const menu = page.locator('[data-testid="api-environment-menu"]');
  await expect(menu).toBeVisible();

  // The trigger sits flush against its toolbar's right edge, so the popover pins to the control's
  // right edge instead of being clamped by shift().
  const selectBox = await select.boundingBox();
  const menuBox = await menu.boundingBox();
  if (!selectBox || !menuBox) throw new Error('api-environment-select or its menu has no box');
  expect(Math.round(menuBox.x + menuBox.width)).toBe(Math.round(selectBox.x + selectBox.width));

  const offRow = page.locator('[data-testid="api-environment-option-off"]');
  await expect(offRow.locator(part('swatch-none'))).toHaveCount(1);

  const rows = page.locator('[data-testid="api-environment-option"]');
  await expect(rows).toHaveCount(2);
  const prodRow = rows.filter({ hasText: 'Prod' });
  const stagingRow = rows.filter({ hasText: 'Staging' });
  await expect(prodRow.locator('[data-testid="menu-swatch"]')).toHaveCount(1);
  await expect(prodRow.locator(part('swatch-none'))).toHaveCount(0);
  await expect(stagingRow.locator(part('swatch-none'))).toHaveCount(1);

  await prodRow.click();
  await expect(menu).toHaveCount(0);
  await expect(select).toHaveAttribute('data-value', 'prod');
});

test('an environment’s colour reaches the request view’s head band, and changes when the active environment changes (P18 D17)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    // Two answers consumed in order: env-a on mount, env-b after the switch (the list is re-fetched
    // after every mutation).
    { channel: IPC.variablesListEnvironments, response: [GRPC_ENV_COLOR_A, GRPC_ENV_COLOR_B] },
    {
      channel: IPC.variablesListEnvironments,
      response: [
        { ...GRPC_ENV_COLOR_A, isActive: false },
        { ...GRPC_ENV_COLOR_B, isActive: true },
      ],
    },
    { channel: IPC.variablesSetActiveEnvironment, args: { id: 'env-b' }, response: null },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const head = page.locator('[data-testid="http-request-view"] [data-testid="view-head"]');
  await expect(head).toHaveCSS('background-color', hueBand('blue').rest);
  await expect(head).toHaveAttribute('data-hue', 'blue');
  await expect(head.locator('[data-testid="conn-dot"]')).toHaveCount(0);

  await page.click('[data-testid="api-environment-select"]');
  await page.click('[data-testid="api-environment-option"][data-value="staging"]');

  await expect(head).toHaveAttribute('data-hue', '');
});

test('the Variables grid: name and value cells of three consecutive rows share left edges (D9)', async ({
  relaunch,
}) => {
  const VARS = [
    {
      id: 'var-1',
      scope: 'collection',
      ownerId: 'col-1',
      name: 'a',
      value: '1',
      isSecret: false,
      secretSet: false,
      sortOrder: 0,
      description: '',
    },
    {
      id: 'var-2',
      scope: 'collection',
      ownerId: 'col-1',
      name: 'b',
      value: '',
      isSecret: true,
      secretSet: true,
      sortOrder: 1,
      description: '',
    },
    {
      id: 'var-3',
      scope: 'collection',
      ownerId: 'col-1',
      name: 'c',
      value: '3',
      isSecret: false,
      secretSet: false,
      sortOrder: 2,
      description: '',
    },
  ];
  const VARIABLES_TAB = {
    id: 'tab-vs-1',
    connectionId: null,
    path: 'environments',
    kind: 'environments-editor',
    order: 0,
    active: true,
    state: {},
    workspaceId: null,
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [VARIABLES_TAB] },
    {
      channel: IPC.collectionsList,
      response: {
        collections: [
          {
            id: 'col-1',
            name: 'Orders API',
            sortOrder: 0,
            createdAt: '2026-01-01T00:00:00.000Z',
            updatedAt: '2026-01-01T00:00:00.000Z',
            file: '/home/test/api/collection.json',
            environment: '',
          },
        ],
        items: [],
      },
    },
    { channel: IPC.variablesListEnvironments, response: [] },
    { channel: IPC.variablesList, args: { scope: 'collection', ownerId: 'col-1' }, response: VARS },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();
  const rows = page.locator('[data-testid^="matrix-row-"][data-lock]');
  await expect(rows).toHaveCount(3);

  async function cellX(rowIndex: number, selector: string): Promise<number> {
    const box = await rows.nth(rowIndex).locator(selector).boundingBox();
    if (!box) throw new Error(`row ${rowIndex} ${selector} has no box`);
    return box.x;
  }

  for (const selector of ['[data-testid^="matrix-name-"]', '[data-testid^="matrix-cell-"]']) {
    const [x0, x1, x2] = await Promise.all([
      cellX(0, selector),
      cellX(1, selector),
      cellX(2, selector),
    ]);
    expect(x1).toBe(x0);
    expect(x2).toBe(x0);
  }
});
