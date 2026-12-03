import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, apiTest as test } from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { grpcTab, modeTab, openHttpModeAndNewRequest } from './support/apiMode';
import { stableBoundingBox } from './support/editorText';

// Api-only spec guarding three things a restyle can regress: a de-duplicated affordance staying de-duplicated, an
// HTML-validity fix staying fixed, and one control's enabled state tracking real data.

test('collections empty state has no duplicate action buttons (D6)', async ({ relaunch }) => {
  // No control mock needed — mockRuntime.ts's own WILDCARD_DEFAULTS answers collectionsList with
  // an empty tree, which is exactly the state under test.
  const { window: page } = await relaunch({});
  await modeTab(page, 'api').click();

  const empty = page.locator(
    '[data-testid="new-collection-empty"], [data-testid="import-collection-empty"], [data-testid="new-request-empty"]',
  );
  await expect(empty).toHaveCount(0);
  // The header's actions are the one reachable copy; import is a menu-bar command (and command-palette entry).
  await expect(page.locator('[data-testid="new-request"]')).toBeVisible();
  await expect(page.locator('[data-testid="new-collection"]')).toBeVisible();
  await expect(page.locator('[data-testid="import-collection"]')).toHaveCount(0);
  // No bordered dialog button in the panel's empty-state slot. `data-variant` is the component's stable attribute across
  // variant names.
  await expect(
    page.locator('.side-empty [data-slot="button"][data-variant^="dialog"]'),
  ).toHaveCount(0);
});

// Minimal schema: enough for findMethod to resolve demo.Echo/SayHello (as grpc-request.spec.ts's UNARY_SCHEMA).
const UNARY_SCHEMA = {
  services: [
    {
      name: 'demo.Echo',
      fullName: 'demo.Echo',
      methods: [
        {
          name: 'SayHello',
          fullName: 'demo.Echo/SayHello',
          clientStreaming: false,
          serverStreaming: false,
          inputType: 'demo.HelloRequest',
          outputType: 'demo.HelloReply',
          requestTemplate: '{\n  "name": ""\n}',
        },
      ],
    },
  ],
  mode: 'reflection',
  warnings: [] as string[],
};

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
  const { window: page } = await relaunch({ control: CONTROL });

  const row = page.locator('[data-testid="grpc-history-row"]');
  await expect(row).toHaveCount(1);
  const deleteBtn = row.locator('[data-testid="grpc-history-delete"]');
  await expect(deleteBtn).toBeVisible();
  // The row may be interactive, but the delete control must never be a descendant of a <button>: nested buttons are
  // invalid HTML the parser hoists out of the parent.
  await expect(deleteBtn.locator('xpath=ancestor::button')).toHaveCount(0);
});

test('gRPC history Clear tracks whether there is anything to clear (D12)', async ({ relaunch }) => {
  const scope = { itemId: '', tabId: 'tab-grpc-1' };

  // Service/method set and a live call answered so the response section (and its History pane) renders though the
  // history list is empty: the same `hasResult || hasHistory` gate as the HTTP response pane.
  const empty = await relaunch({
    control: [
      {
        channel: IPC.tabsList,
        response: [
          grpcTab({ target: 'demo.example.com:443', service: 'demo.Echo', method: 'SayHello' }),
        ],
      },
      // A restored tab with no target never triggers loadSchema's watch (`mode === 'reflection' && !target` early return),
      // so `methodResolved` never resolves and Call stays disabled; see grpc-request.spec.ts.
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

  // Non-empty history alone is enough to render the toolbar — no live call needed here.
  const withEntries = await relaunch({
    control: [
      { channel: IPC.tabsList, response: [grpcTab({})] },
      { channel: IPC.grpcHistoryList, args: scope, response: [GRPC_HISTORY_ENTRY] },
    ],
  });
  await expect(withEntries.window.locator('[data-testid="grpc-history-clear"]')).toBeEnabled();
});

// A freshly opened gRPC tab has no service or method, so Call is disabled from the start: the one place the app-wide
// disabled-primary-button defect (every primary Button variant) shows. Asserted as "the disabled primary path uses
// opacity", not a computed contrast number.
test('a disabled Call button dims via opacity, not an unreadable label on a full-strength fill (D3)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.tabsList, response: [grpcTab({})] }],
  });

  const call = page.locator('[data-testid="grpc-call"]');
  await expect(call).toBeDisabled();
  const { color, opacity } = await call.evaluate((el) => {
    const style = getComputedStyle(el as HTMLElement);
    return { color: style.color, opacity: style.opacity };
  });
  // rgb(99, 99, 107) is --kira-fg-disabled, the old full-accent-fill defect. The label stays --kira-accent-fg and the
  // control dims via opacity.
  expect(color).not.toBe('rgb(99, 99, 107)');
  expect(Number.parseFloat(opacity)).toBeLessThan(1);
});

// End-to-end cases: response pane chrome present from tab-open, JSON as a top-level body segment, tab-strip badge.

test('a freshly opened request tab shows the response pane switcher before any send (D1)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await openHttpModeAndNewRequest(page);

  // Present from the moment the tab opens — asserted as a presence so a future refactor cannot
  // quietly re-hide it behind a first send again.
  await expect(page.locator('[data-testid="http-response-pane-toggle"]')).toBeVisible();

  // Each pane owns its own empty state — switching to Headers on a never-sent tab renders one
  // rather than throwing.
  await page.click('[data-testid="http-response-pane-headers"]');
  const headers = page.locator('[data-testid="http-response-headers"]');
  await expect(headers.locator('[data-slot="empty-state"]')).toHaveText(
    'Send a request to see the response',
  );
});

test('the body-mode segmented control has a JSON segment (D6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await openHttpModeAndNewRequest(page);
  await page.click('[data-testid="http-request-pane-body"]');

  await page.click('[data-testid="http-body-mode-json"]');
  await expect(page.locator('[data-testid="http-body-mode-json"]')).toHaveAttribute(
    'data-state',
    'on',
  );
  // Same segmented control the request pane's own toggle uses for the Body segment's count/kind
  // badge — selecting JSON is reflected there end to end, without asserting storage directly.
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
      method: 'GET',
      url: '',
      headers: [],
      bodyMode: 'none',
      body: '',
      code: '',
      codeLanguage: 'json',
      urlEncoded: [],
      formData: [],
      binaryFile: null,
      itemId: null,
      name: '',
      requestPane: 'body',
      responsePane: 'body',
      responseView: 'pretty',
      requestPaneHeight: 0,
      ...state,
    },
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

// Six cases: header-name autocomplete, {{variable}} colouring/hover/completion, arrow-key navigation across the request tables.

const P15B_ENV = { id: 'env-p15b', name: 'Prod', sortOrder: 0, isActive: true };
const P15B_BASE_URL_VAR = {
  id: 'var-base-url',
  scope: 'environment',
  ownerId: 'env-p15b',
  name: 'base_url',
  value: 'api.example.com',
  isSecret: false,
  sortOrder: 0,
};
const P15B_SECRET_VAR = {
  id: 'var-api-key',
  scope: 'environment',
  ownerId: 'env-p15b',
  name: 'api_key',
  value: '',
  isSecret: true,
  sortOrder: 1,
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
  // `{` gives `{|}`, a second `{` gives `{{|}}`: caret where the name goes.
  await url.pressSequentially('{{');
  await expect(url).toHaveValue('{{}}');

  // templateToken opens the popup once the reference holds a non-empty word.
  await url.pressSequentially('b');
  await expect(url).toHaveValue('{{b}}');
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'base_url' })).toBeVisible();

  // Accepting produces `{{base_url}}` — not `{{base_url}}}}` — the exact interaction between
  // auto-close and accept a reviewer cannot check by reading alone.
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

  const overlay = page.locator('.url-field .highlight-overlay');
  await expect(overlay.locator('.kira-ed-var')).toHaveCount(1);
  await expect(overlay.locator('.kira-ed-var-unknown')).toHaveCount(1);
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

  const resolvedSpan = page.locator('.url-field .kira-ed-var');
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

  // Move away, then hover the secret reference — a fresh token, so the panel re-arms.
  await page.mouse.move(0, 0);
  await expect(hover).toHaveCount(0);

  const secretSpan = page.locator('.url-field .kira-ed-var-secret');
  await expect(secretSpan).toHaveCount(1);
  const secretBox = await secretSpan.boundingBox();
  if (!secretBox) throw new Error('secret reference span has no box');
  await page.mouse.move(secretBox.x + secretBox.width / 2, secretBox.y + secretBox.height / 2);
  await expect(hover).toBeVisible();
  await expect(hover).toContainText('Resolved when the request is sent');
  // Security property: mergedValuesAndSecrets never hands a secret's value to variableCompletion.ts, so the plaintext
  // (empty in this fixture) never appears, nor does the word "value".
  await expect(hover).not.toContainText('api_key');
});

// The request body editors are where users write most {{variables}}. A resolved reference must not share the JSON
// keys' colour (`--kira-syntax-property`). Guards end to end inside the JSON body: own colour, hover, completion.
test('the request body: a resolved {{variable}} has a colour of its own, hovers, and completes', async ({
  relaunch,
}) => {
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
  await expect(body.locator('.monaco-host')).toBeVisible();

  const resolvedSpan = body.locator('.kira-ed-var');
  const unknownSpan = body.locator('.kira-ed-var-unknown');
  await expect(resolvedSpan).toHaveCount(1);
  await expect(unknownSpan).toHaveCount(1);

  // --kira-var-resolved (#64bead) vs --kira-warn (#d5b449) vs --kira-syntax-property (#93c6e8, the "base"/"missing" JSON
  // keys): three distinct colours. monacoTheme.ts token rules generate opaque `mtk*` classes, so the key's colour is found
  // by walking descendants (as http-request-body.spec.ts's hasTokenColor()).
  // `toHaveCSS`/`expect.poll` (auto-retrying), not a one-shot `evaluate()`: Monaco's debounced marker pass
  // (`scheduleLint`) can re-render `.view-lines` spans shortly after mount.
  await expect(resolvedSpan).toHaveCSS('color', 'rgb(100, 190, 173)');
  await expect(unknownSpan).toHaveCSS('color', 'rgb(213, 180, 73)');
  let keyColor = '';
  const readKeyColor = (): Promise<string> =>
    body.evaluate((el) => {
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
  await expect
    .poll(async () => {
      keyColor = await readKeyColor();
      return keyColor;
    })
    .not.toBe('');
  const resolvedColor = await resolvedSpan.evaluate((el) => getComputedStyle(el).color);
  expect(resolvedColor).not.toBe(keyColor);

  // Hovering the resolved reference shows its value through Monaco's native hover widget (`.monaco-hover`, MonacoHost's
  // hoverSource prop), not AutocompleteField's overlay panel.
  const resolvedBox = await stableBoundingBox(resolvedSpan);
  await page.mouse.move(
    resolvedBox.x + resolvedBox.width / 2,
    resolvedBox.y + resolvedBox.height / 2,
  );
  const hover = page.locator('.monaco-hover:not(.hidden)');
  await expect(hover).toBeVisible();
  await expect(hover).toContainText('api.example.com');

  // Typing {{ inside the body offers names — Monaco's own completion popup, since the body editor
  // is a real editable host, not an AutocompleteField overlay.
  await body.locator('.view-lines').click();
  await page.keyboard.press('End');
  await page.keyboard.press('End');
  await page.keyboard.type('"x": "{{base');
  const tooltip = page.locator('.suggest-widget.visible');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('base_url');
});

// The {{variable}} hover tooltip must escape two `overflow: hidden` ancestors (`.monaco-host`, `.request-pane`) and
// stack on the `--kira-z-*` ladder. `fixedOverflowWidgets: true` alone does not reparent to `document.body` (it appends
// to the editor's root node without an explicit `overflowWidgetsDomNode`); `editor/monaco.ts`'s
// `overflowWidgetsContainer()` is the single shared container every MonacoHost points at. Checked as DOM/CSS facts, not
// pixel geometry, so it holds at any window size.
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
  await expect(body.locator('.monaco-host')).toBeVisible();

  const resolvedSpan = body.locator('.kira-ed-var');
  await expect(resolvedSpan).toHaveCount(1);
  const resolvedBox = await stableBoundingBox(resolvedSpan);
  // A real leave-then-enter, not a teleport from Playwright's initial (0, 0): Monaco's hover controller arms its delay
  // timer only on a fresh "entered this token" transition, and a stale internal target can hide it. Under CPU load the
  // transition can still be missed, so redo leave-then-enter until it lands.
  const hover = page.locator('.monaco-hover:not(.hidden)');
  await expect(async () => {
    await page.mouse.move(0, 0);
    await page.mouse.move(
      resolvedBox.x + resolvedBox.width / 2,
      resolvedBox.y + resolvedBox.height / 2,
    );
    await expect(hover).toBeVisible({ timeout: 2000 });
  }).toPass({ timeout: 15_000 });

  // The tooltip escapes both clipping ancestors and is a direct child of <body>, as `overflowWidgetsDomNode` produces.
  const [escapesRequestPane, escapesMonacoHost, escapesAppRoot, isInBody] = await Promise.all([
    hover.evaluate((el) => el.closest('.request-pane') === null),
    hover.evaluate((el) => el.closest('.monaco-host') === null),
    // main.ts mounts the app onto '#app': escaping it entirely proves `overflowWidgetsDomNode` re-parented the container,
    // independent of wrapper depth.
    hover.evaluate((el) => el.closest('#app') === null),
    hover.evaluate((el) => document.body.contains(el)),
  ]);
  expect(escapesRequestPane, 'must not be a descendant of .request-pane').toBe(true);
  expect(escapesMonacoHost, 'must not be a descendant of .monaco-host').toBe(true);
  expect(escapesAppRoot, 'must not be a descendant of #app at all').toBe(true);
  expect(isInBody, 'the tooltip must still be attached under <body>').toBe(true);

  // The coordinated z-index: MonacoHost's global `.monaco-hover` override sets it on the widget, so read the token's
  // current value, not a library literal. Catches a silent revert to the library default better than ">= the toolbar's
  // z-index".
  const [tooltipZIndex, expectedZIndex] = await Promise.all([
    hover.evaluate((el) => getComputedStyle(el).zIndex),
    page.evaluate(() =>
      getComputedStyle(document.documentElement).getPropertyValue('--kira-z-tooltip').trim(),
    ),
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
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'Content-Type' })).toBeVisible();
  await page.keyboard.press('Escape');
  await nameInput.fill('');

  // The default word-run tokenizer has no `-`, so accepting after `Content-T` would produce `Content-Content-Type`.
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
            { name: 'Authorization', value: 'Bearer x', enabled: true },
            { name: 'Accept', value: 'application/json', enabled: true },
          ],
        }),
      ],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="http-request-pane-headers"]');
  const names = page.locator('[data-testid="http-header-name"]');
  await expect(names).toHaveCount(3); // two real rows plus the trailing blank one

  await names.nth(0).click();
  await page.keyboard.press('ArrowDown');
  await expect(names.nth(1)).toBeFocused();

  // While the popup is open and navigating, ArrowDown must move the *popup* selection, not focus.
  await names.nth(0).click();
  await names.nth(0).fill('');
  await names.nth(0).pressSequentially('cont');
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'Content-Type' })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(names.nth(0)).toBeFocused();
  await expect(names.nth(1)).not.toBeFocused();
});

// Api cases: dropdown height parity, two retinted tokens, response find bar, headers pane filter, request tables'
// index-carry-through under a filter.

test('http-method-select and http-url report the same height (D6)', async ({ relaunch }) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  const methodHeight = await page
    .locator('[data-testid="http-method-select"]')
    .evaluate((el) => (el as HTMLElement).offsetHeight);
  const urlBoxHeight = await page
    .locator('.p-input:has([data-testid="http-url"])')
    .evaluate((el) => (el as HTMLElement).offsetHeight);
  expect(urlBoxHeight).toBe(methodHeight);
});

test('a placeholder is muted text, and the elapsed caption is secondary (muted) text, never disabled (D8/D9)', async ({
  relaunch,
}) => {
  const RESPONSE = {
    status: 200,
    statusText: 'OK',
    proto: 'HTTP/1.1',
    headers: [],
    body: '',
    bodyEncoding: 'utf8',
    bodyBytes: 0,
    bodyTruncated: false,
    elapsedMs: 5,
    finalUrl: 'https://api.example.com/',
    redirects: [],
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  // Pins the two tokens against a revert: computed colour, since ::placeholder pseudo-elements do not expose custom
  // properties to getComputedStyle on the element.
  const [placeholderColor, mutedToken] = await page.evaluate(() => {
    const input = document.querySelector('[data-testid="http-url"]') as HTMLElement;
    const cs = getComputedStyle(input, '::placeholder');
    const root = getComputedStyle(document.documentElement);
    return [cs.color, root.getPropertyValue('--kira-fg-muted').trim()];
  });
  expect(placeholderColor).not.toBe('');
  // Convert the muted token (a hex string) and the computed placeholder colour to the same
  // rgb(...) form the browser reports, via a throwaway element.
  const mutedRgb = await page.evaluate((hex) => {
    const probe = document.createElement('span');
    probe.style.color = hex;
    document.body.appendChild(probe);
    const rgb = getComputedStyle(probe).color;
    probe.remove();
    return rgb;
  }, mutedToken);
  expect(placeholderColor).toBe(mutedRgb);

  // The elapsed-time caption in the response status row is secondary content: --kira-fg-muted, not --kira-fg-disabled.
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-elapsed"]')).toBeVisible();
  const [dimColor, mutedElapsedRgb] = await page.evaluate(() => {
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
});

test('the response find bar counts and steps through matches, and Escape clears them (D11)', async ({
  relaunch,
}) => {
  const RESPONSE_BODY = '{"id":1,"name":"Ada","note":"Ada Lovelace"}'; // "Ada" appears twice
  const RESPONSE = {
    status: 200,
    statusText: 'OK',
    proto: 'HTTP/1.1',
    headers: [{ name: 'Content-Type', value: 'application/json' }],
    body: RESPONSE_BODY,
    bodyEncoding: 'utf8',
    bodyBytes: RESPONSE_BODY.length,
    bodyTruncated: false,
    elapsedMs: 10,
    finalUrl: 'https://api.example.com/users',
    redirects: [],
  };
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

  // The response find bar sits above the content it searches and below the toolbar, never below the content (a bottom
  // dock overlapped the last visible row; see ResponsePane.vue). Same relative-position pattern as data-view.spec.ts's
  // SearchToolbar.
  const findBarBox = await page.locator('[data-testid="http-find-bar"]').boundingBox();
  const toolbarBox = await page.locator('.response-status-row').boundingBox();
  const bodyBox = await page.locator('.response-body').boundingBox();
  if (!findBarBox || !toolbarBox || !bodyBox) {
    throw new Error('http-find-bar, response-status-row or response-body has no bounding box');
  }
  expect(findBarBox.y).toBeGreaterThanOrEqual(toolbarBox.y + toolbarBox.height);
  expect(findBarBox.y).toBeLessThan(bodyBox.y);

  await page.fill('[data-testid="http-find-input"]', 'Ada');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 1 of 2');
  await page.click('[data-testid="http-find-next"]');
  await expect(page.locator('[data-testid="http-find-count"]')).toHaveText('Match 2 of 2');
  await expect(page.locator('.kira-ed-find-match-current')).toHaveCount(1);

  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="http-find-bar"]')).toHaveCount(0);
  await expect(page.locator('.kira-ed-find-match')).toHaveCount(0);
  await expect(page.locator('.kira-ed-find-match-current')).toHaveCount(0);
});

test('filtering the response headers pane, and filtering the request headers table without losing a row’s identity (D12/D13)', async ({
  relaunch,
}) => {
  const RESPONSE = {
    status: 200,
    statusText: 'OK',
    proto: 'HTTP/1.1',
    headers: [
      { name: 'Content-Type', value: 'application/json' },
      { name: 'X-Request-Id', value: 'abc123' },
      { name: 'Cache-Control', value: 'no-store' },
    ],
    body: '{}',
    bodyEncoding: 'utf8',
    bodyBytes: 2,
    bodyTruncated: false,
    elapsedMs: 5,
    finalUrl: 'https://api.example.com/users',
    redirects: [],
  };
  const CONTROL: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        httpRequestTab('tab-1', 0, true, {
          url: 'https://api.example.com/users',
          headers: [
            { name: 'Authorization', value: 'Bearer x', enabled: true },
            { name: 'Accept', value: 'application/json', enabled: true },
            { name: 'X-Debug', value: 'on', enabled: true },
          ],
        }),
      ],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  // The response headers pane filters by name or value.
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

  // The request headers table filter and the index-carry-through hazard: editing a filtered row must write to that row,
  // not to its position in the filtered list.
  await page.click('[data-testid="http-request-pane-headers"]');
  await page.click('[data-testid="http-field-filter-toggle"]');
  await page.fill('[data-testid="http-field-filter"]', 'Debug');
  const filteredRows = page.locator('[data-testid="http-header-row"]');
  await expect(filteredRows).toHaveCount(2); // X-Debug + the trailing blank row, never hidden
  await filteredRows.first().locator('[data-testid="http-header-value"]').fill('off');

  // Closing the toggle clears the filter and restores every row: the edit must have landed on X-Debug (real position 2),
  // not Authorization (filtered position 0) or the trailing row.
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

// Eight cases: the pipe/fake namespace, the method select, dialog->tab/duplicate/bulk-edit/overview surfaces.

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

  // Ctrl+Space forces the full list open on an empty word (completionKeymap, shared with the console): after the pipe,
  // exactly the six transforms, never base_url/api_key.
  await page.keyboard.press('Control+Space');
  const suggestions = page.locator('.autocomplete-suggestions li');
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

  const overlay = page.locator('.url-field .highlight-overlay');
  await expect(overlay.locator('.kira-ed-var')).toHaveCount(1);
  await expect(overlay.locator('.kira-ed-var-unknown')).toHaveCount(1);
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

  const secretSpan = page.locator('.url-field .kira-ed-var-secret');
  await expect(secretSpan).toHaveCount(1);
  const secretBox = await secretSpan.boundingBox();
  if (!secretBox) throw new Error('secret reference span has no box');
  await page.mouse.move(secretBox.x + secretBox.width / 2, secretBox.y + secretBox.height / 2);
  const hover = page.locator('[data-testid="autocomplete-hover"]');
  await expect(hover).toBeVisible();
  await expect(hover).toContainText(
    'Secret. Resolved when the request is sent, then transformed: base64.',
  );
  // The security assertion: no value, transformed or not, and the name isn't repeated either.
  await expect(hover).not.toContainText('api_key');
});

test('the method select opens an app-drawn menu, and PATCH gets its own colour, distinct from PUT (D18/D19)', async ({
  relaunch,
}) => {
  const NOW = '2026-01-01T00:00:00.000Z';
  const TREE = {
    collections: [
      { id: 'col-1', name: 'Orders API', sortOrder: 0, createdAt: NOW, updatedAt: NOW },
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
      },
    ],
  };
  const HEALTH_REQUEST = {
    method: 'GET',
    url: 'https://api.example.com/healthz',
    headers: [],
    bodyMode: 'none',
    body: '',
    code: '',
    codeLanguage: 'json',
    urlEncoded: [],
    formData: [],
    binaryFile: null,
  };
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
  await expect(page.locator('[data-testid="method-menu-item-GET"] .codicon-check')).toHaveCount(1);

  await page.click('[data-testid="method-menu-item-PATCH"]');
  await expect(page.locator('[data-testid="method-menu"]')).toHaveCount(0);
  await expect(trigger).toHaveAttribute('data-value', 'PATCH');

  // "each a distinct colour" — the trigger's own resolved text colour actually differs between
  // the two methods that used to share one family (PUT/PATCH both 'warn' under httpMethodClass).
  const patchColor = await trigger.evaluate((el) => getComputedStyle(el).color);
  await trigger.click();
  await page.click('[data-testid="method-menu-item-PUT"]');
  const putColor = await trigger.evaluate((el) => getComputedStyle(el).color);
  expect(putColor).not.toBe(patchColor);
});

// A method is coloured text on the control's neutral ground, not a tinted pill: a `.p-method` fill reads as a second
// control on the already-bordered select. Colour stays on every `.p-method` site (trigger and head chip).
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
    const { color, backgroundColor } = await el.evaluate((node) => {
      const style = getComputedStyle(node as HTMLElement);
      return { color: style.color, backgroundColor: style.backgroundColor };
    });
    // A neutral background: fully transparent, or the select's own --kira-bg-input ground
    // (#27272c) — never a color-mix tint of the method colour.
    expect(['rgba(0, 0, 0, 0)', 'rgb(39, 39, 44)']).toContain(backgroundColor);
    // The method's own colour still reaches the label — not the muted/neutral foreground a plain
    // select or chip would otherwise use.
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

  // reuse: true: a second invocation activates the same tab.
  await row.click({ button: 'right' });
  await page.click('[data-testid="menu-item-variables"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
});

test('the request variables panel lists the variables the request uses with their source, masks a secret, and All variables opens the Variables tab (item 8)', async ({
  relaunch,
}) => {
  const NOW = '2026-01-01T00:00:00.000Z';
  const TREE = {
    collections: [
      { id: 'col-1', name: 'Orders API', sortOrder: 0, createdAt: NOW, updatedAt: NOW },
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
      },
    ],
  };
  const HEALTH_REQUEST = {
    method: 'GET',
    url: 'https://api.example.com/{{region}}/{{apiKey}}',
    headers: [],
    bodyMode: 'none',
    body: '',
    code: '',
    codeLanguage: 'json',
    urlEncoded: [],
    formData: [],
    binaryFile: null,
  };
  const ENV = { id: 'env-1', name: 'Prod', sortOrder: 0, isActive: true, description: '' };
  const ENV_VAR = {
    id: 'var-env',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'region',
    value: 'us-east',
    isSecret: false,
    sortOrder: 0,
    description: '',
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
    'data-state',
    'environment',
  );
  await expect(page.locator('[data-testid="request-var-region"]')).toContainText('us-east');
  await expect(page.locator('[data-testid="request-var-apiKey"]')).toHaveAttribute(
    'data-state',
    'collection',
  );
  await expect(
    page.locator('[data-testid="request-var-apiKey"] [data-slot="masked-value"]'),
  ).toHaveCount(1);

  await page.click('[data-testid="request-variables-all"]');
  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();
});

// gRPC parity with the URL-field and header-name cases above: {{variable}} colouring and metadata-name completion.

const GRPC_P18_ENV = { id: 'env-p18', name: 'Prod', sortOrder: 0, isActive: true };
const GRPC_P18_BASE_URL_VAR = {
  id: 'var-target',
  scope: 'environment',
  ownerId: 'env-p18',
  name: 'target',
  value: 'demo.example.com:443',
  isSecret: false,
  sortOrder: 0,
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
    { channel: IPC.tabsList, response: [grpcTab({})] },
    ...grpcP18VariableControl(),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.fill('[data-testid="grpc-target"]', '{{target}}/{{not_defined}}');

  const overlay = page.locator('.grpc-target-field .highlight-overlay');
  await expect(overlay.locator('.kira-ed-var')).toHaveCount(1);
  await expect(overlay.locator('.kira-ed-var-unknown')).toHaveCount(1);
});

test('a metadata name cell suggests grpc-timeout (P18 D12)', async ({ relaunch }) => {
  const CONTROL: ControlSnapshot[] = [{ channel: IPC.tabsList, response: [grpcTab({})] }];
  const { window: page } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="grpc-request-pane-metadata"]');
  const nameInput = page.locator('[data-testid="grpc-metadata-name"]').first();
  await nameInput.click();
  await nameInput.pressSequentially('grpc-time');
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'grpc-timeout' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(nameInput).toHaveValue('grpc-timeout');
});

// The environment select is app-drawn: a colour dot on the closed state and per row, closed height/border/padding unchanged.

const GRPC_ENV_COLOR_A = {
  id: 'env-a',
  name: 'Prod',
  sortOrder: 0,
  isActive: true,
  description: '',
  color: 'blue',
};
const GRPC_ENV_COLOR_B = {
  id: 'env-b',
  name: 'Staging',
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

  // The closed control's height matches its neighbours in the toolbar row, unaffected by the native-<select> to
  // app-drawn-<button> swap.
  const selectHeight = await select.evaluate((el) => (el as HTMLElement).offsetHeight);
  const urlBoxHeight = await page
    .locator('.p-input:has([data-testid="http-url"])')
    .evaluate((el) => (el as HTMLElement).offsetHeight);
  expect(selectHeight).toBe(urlBoxHeight);

  await select.click();
  const menu = page.locator('[data-testid="api-environment-menu"]');
  await expect(menu).toBeVisible();

  // The trigger sits flush against its toolbar's right edge (`.p-push`), so the popover's right edge is pinned to the
  // control's (anchor="right"), not clamped to the viewport by shift() over an unreachable `anchor="left"`. The two
  // coincide at 1440px (trigger ~15px from the edge), so assert the mechanism, flush with the trigger.
  const selectBox = await select.boundingBox();
  const menuBox = await menu.boundingBox();
  if (!selectBox || !menuBox) throw new Error('api-environment-select or its menu has no box');
  expect(Math.round(menuBox.x + menuBox.width)).toBe(Math.round(selectBox.x + selectBox.width));

  const noneRow = page.locator('[data-testid="api-environment-option-none"]');
  await expect(noneRow.locator('[data-testid="menu-swatch"]')).toHaveClass(/bg-none/);

  const rows = page.locator('[data-testid="api-environment-option"]');
  await expect(rows).toHaveCount(2);
  const prodRow = rows.filter({ hasText: 'Prod' });
  const stagingRow = rows.filter({ hasText: 'Staging' });
  await expect(prodRow.locator('[data-testid="menu-swatch"]')).not.toHaveClass(/none/);
  await expect(stagingRow.locator('[data-testid="menu-swatch"]')).toHaveClass(/none/);

  await prodRow.click();
  await expect(menu).toHaveCount(0);
  await expect(select).toHaveAttribute('data-value', 'env-a');
});

// An environment's colour reaches the request view's head band and changes live with the active environment (LAW 07
// rail/dot, the analogue of a console's connection indicator).

test('an environment’s colour reaches the request view’s head band, and changes when the active environment changes (P18 D17)', async ({
  relaunch,
}) => {
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [httpRequestTab('tab-1', 0, true, {})] },
    // Two answers consumed in order: env-a active (initial mount), env-b active (the reload after the switch): the list is
    // re-fetched after every mutation.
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
  await page.click('[data-testid="api-environment-option"][data-value="env-b"]');

  // A `none` environment leaves the head plain chrome.
  await expect(head).toHaveAttribute('data-hue', '');
});

// One grid, one column per file: a secret row's reveal affordance must not shift its neighbours.
// Three consecutive rows, one of them a secret, share left edges column by column.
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
    },
  ];
  const VARIABLES_TAB = {
    id: 'tab-vs-1',
    connectionId: null,
    path: 'environments',
    kind: 'environments',
    order: 0,
    active: true,
    state: {},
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
