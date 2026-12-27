import type { ConnectionKind } from '@shared/domain/connection';
import { DEFAULT_PORT } from '@shared/domain/connection';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { APP_PATH, DB_PATH } from './postgresFixture';
import { connectionRow, expandRow, openRowMenu } from './tree';

export function newConnectionArgs(
  name: string,
  kind: string,
  database: string | null = null,
): Record<string, unknown> {
  return {
    name,
    kind,
    color: 'none',
    mode: 'fields',
    readOnly: false,
    host: database === null ? 'localhost' : null,
    port: database === null ? (DEFAULT_PORT[kind as ConnectionKind] ?? null) : null,
    database,
    username: null,
    password: null,
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
    explainThresholdRows: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    mcpReview: { read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' },
    mcpMaskedMode: 'inherit',
    mcpStatementTimeoutSec: 10,
    mcpTables: null,
    maskReviewOn: false,
  };
}

export function connectionCreateArgs(name: string, _color?: string): Record<string, unknown> {
  return newConnectionArgs(name, 'postgres');
}

/** Creates a connection through the dialog and closes the file dialog that opens next. */
export async function createConnection(
  page: UiPage,
  kind: string,
  name: string,
  database?: string,
): Promise<void> {
  await page.click('[data-testid="add-connection"]');
  await page.click(`[data-testid="connection-kind-${kind}"]`);
  await page.fill('[data-testid="new-connection-name"]', name);
  if (database !== undefined) await page.fill('[data-testid="new-connection-database"]', database);
  await page.click('[data-testid="new-connection-create"]');
  await expect(page.locator('[data-testid="new-connection-dialog"]')).toHaveCount(0);
  await page.click('[data-testid="connection-file-close"]');
  await expect(page.locator('[data-testid="connection-file-dialog"]')).toHaveCount(0);
}

/** Connects the first connection row from its menu; `name` narrows the row the waits watch. */
export async function connectFirst(page: UiPage, name?: string): Promise<void> {
  const row = connectionRow(page, name);
  await expect(row).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(row.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
}

export interface ConnectAndExpandOptions {
  readonly autoExplain?: boolean;
}

export async function connectAndExpand(
  page: UiPage,
  name: string,
  _color?: string,
  _options: ConnectAndExpandOptions = {},
): Promise<void> {
  await createConnection(page, 'postgres', name);
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
}

export async function connectRedis(page: UiPage, name: string, _color: string): Promise<void> {
  await createConnection(page, 'redis', name);
  await connectFirst(page);
}

export interface ConnectMongoOptions {
  readonly expand?: boolean;
  readonly dbPath?: string;
}

export async function connectMongo(
  page: UiPage,
  name: string,
  _color: string,
  options: ConnectMongoOptions = {},
): Promise<void> {
  await createConnection(page, 'mongodb', name);
  await connectFirst(page);
  if (options.expand) {
    if (!options.dbPath) throw new Error('connectMongo: dbPath is required when expand is true');
    await expandRow(page, '');
    await expandRow(page, options.dbPath);
  }
}

export async function openConsoleFromMenu(page: UiPage, path: string): Promise<void> {
  await openRowMenu(page, path);
  await page.click('[data-testid="menu-item-open-console"]');
}

export async function disconnectConnection(page: UiPage): Promise<void> {
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-disconnect"]');
}
