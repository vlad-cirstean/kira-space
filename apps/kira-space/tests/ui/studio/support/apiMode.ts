import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

// One shared copy of ModeTab/openHttpModeAndNewRequest/grpcTab/httpResponse/savedHttpRequest.

export function modeTab(
  page: UiPage,
  mode: 'studio' | 'api' | 'automations' | 'docker',
): UiLocator {
  return page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);
}

export async function openHttpModeAndNewRequest(page: UiPage): Promise<void> {
  await modeTab(page, 'api').click();
  await expect(page.locator('[data-testid="api-start"]')).toBeVisible();
  await page.click('[data-testid="new-request-start"]');
}

/**
 * `base` overrides the default state fields before `state`; grpc-request.spec.ts defaults to
 * `responsePane: 'messages'`.
 */
export function grpcTab(
  state: Record<string, unknown> = {},
  base: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    id: 'tab-grpc-1',
    connectionId: null,
    workspaceId: null,
    path: 'request',
    kind: 'grpc-request',
    order: 0,
    active: true,
    state: {
      target: '',
      tlsMode: 'tls',
      caFile: '',
      serverName: '',
      descriptorMode: 'reflection',
      protoPath: '',
      importPaths: [],
      service: '',
      method: '',
      message: '',
      metadata: [],
      itemId: null,
      name: '',
      requestPane: 'message',
      responsePane: 'history',
      requestPaneHeight: 0,
      ...base,
      ...state,
    },
  };
}

/**
 * `overrides` wins over `base`; pass a file's `base` for a response fixture whose fields a test
 * relies on.
 */
export function httpResponse(
  overrides: Record<string, unknown> = {},
  base: Record<string, unknown> = {
    status: 200,
    statusText: 'OK',
    proto: 'HTTP/1.1',
    headers: [],
    body: '',
    bodyEncoding: 'utf8',
    bodyBytes: 0,
    bodyTruncated: false,
    elapsedMs: 5,
    finalUrl: 'https://api.example.com/v1',
    redirects: [],
  },
): Record<string, unknown> {
  return { ...base, ...overrides };
}

export async function openHttpMode(page: UiPage): Promise<void> {
  await modeTab(page, 'api').click();
}

export async function openHttpRequestView(page: UiPage): Promise<void> {
  await openHttpModeAndNewRequest(page);
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();
}

/** The saved HTTP request `collectionsGetRequest` returns; `overrides` wins. */
export function savedHttpRequest(
  url: string,
  overrides: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    method: 'GET',
    url,
    headers: [],
    bodyMode: 'none',
    body: '',
    code: '',
    codeLanguage: 'json',
    urlEncoded: [],
    formData: [],
    binaryFile: null,
    paramDescriptions: {},
    ...overrides,
  };
}

/** Describe result for one unary method, `demo.Echo/SayHello`. */
export const UNARY_SCHEMA = {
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

/** A new scratch request reads no environment; this binds it to the active one. */
export async function bindActiveEnvironment(page: UiPage): Promise<void> {
  await page.click('[data-testid="api-environment-select"]');
  await page.click('[data-testid="api-environment-option-active"]');
  await expect(page.locator('[data-testid="api-environment-select"]')).toHaveAttribute(
    'data-value',
    'active',
  );
}

/** The one active environment most request specs seed. */
export const PROD_ENV = {
  id: 'env-1',
  name: 'Prod',
  file: 'prod.environment.yaml',
  sortOrder: 0,
  isActive: true,
  description: '',
  color: 'none',
};
