import type { KeptList } from '@shared/domain/kept';
import { CAPTURE_NOW } from '@workbench/testing/screenshots/capture';
import { contract } from '../../ui/support/contract';

// Agent API fixtures of the story: temporary variables as Settings lists them.

export const API_HOST = 'api.acme.example';
export const API_ENV = { color: 'green', id: 'env-staging', name: 'Staging' } as const;
const keptSource = (request: string, kind: 'script' | 'user') => ({
  client: 'Claude Code 2.1.318',
  kind,
  mcp: 'exec',
  request,
  tool: 'exec',
});
const iso = (offsetMs: number) => new Date(CAPTURE_NOW + offsetMs).toISOString();

/** Temporary variables as Settings lists them, with live times. */
export function storyKeptList(): KeptList {
  const list = contract<KeptList>('kept-vars', 'KeptVarsService.List');
  const [secret, plain] = list.entries;
  if (!secret || !plain) throw new Error('contract kept-vars lacks entries');
  const script = (request: string) => keptSource(request, 'script');
  const exports = 'GET {{base_url}}/v1/exports/{{plain.exportId}}';
  return {
    retentionMinutes: 60,
    entries: [
      {
        ...plain,
        id: 'kv_exportId',
        name: 'exportId',
        bytes: 14,
        preview: '"exp-2026-09"',
        scopeLabel: 'External clients',
        source: script('POST {{base_url}}/v1/exports'),
        createdAt: iso(-12 * 60_000),
        expiresAt: iso(48 * 60_000),
      },
      {
        ...plain,
        id: 'kv_rowCount',
        name: 'rowCount',
        type: 'number',
        bytes: 4,
        preview: '1240',
        scopeLabel: 'External clients',
        source: script(exports),
        createdAt: iso(-3 * 60_000),
        expiresAt: iso(57 * 60_000),
      },
      {
        ...secret,
        id: 'kv_sessionToken',
        name: 'sessionToken',
        bytes: 36,
        scopeLabel: 'External clients',
        source: script('POST {{base_url}}/v1/sessions'),
        createdAt: iso(-25 * 60_000),
        expiresAt: iso(35 * 60_000),
      },
    ],
  };
}
