import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem } from '@workbench/testing/ui/approvals';
import { contract } from './contract';
import { IPC } from './ipcChannels';

const ORIGIN = { client: 'Claude Code 2.1.318', cwd: '~/shop', task: '', step: '', source: '' };

function base(id: string, kind: string, name: string, kindLabel: string, payload: unknown) {
  return liveItem({
    id,
    kind,
    createdAt: 0,
    expiresAt: 0,
    origin: ORIGIN,
    target: { name, kind: kindLabel, color: '', readOnly: false, location: '' },
    operation: { class: 'read', tone: 'neutral' },
    reason: 'permission',
    payload,
  } as ApprovalItem);
}

/** A db.query approval whose statement is `lines` long. */
export function dbQueryItem(id: string, lines: number): ApprovalItem {
  const statement = Array.from({ length: lines }, (_, i) => `select ${i + 1} from shop_t${i}`).join(
    '\n',
  );
  return base(id, 'db.query', 'shop db', 'postgres', {
    connectionId: 'c1',
    enforcement: 'session',
    reviewResult: false,
    statement,
    mode: 'read',
    detected: 'read',
    plan: null,
    reviewOffered: false,
  });
}

/** An exec.run curl approval with a JSON body of `lines` lines. */
export function execRequestItem(id: string, lines: number): ApprovalItem {
  const body = JSON.stringify(
    Object.fromEntries(Array.from({ length: lines - 2 }, (_, i) => [`k${i}`, i])),
    null,
    2,
  );
  return base(id, 'exec.run', 'api.staging.acme.dev', 'http', {
    effect: 'write',
    declared: 'write',
    outside: false,
    raw: '',
    facts: [],
    server: '',
    stage: { binary: 'curl', raw: 'curl -X POST https://api.staging.acme.dev/x' },
    request: {
      method: 'POST',
      url: 'https://api.staging.acme.dev/v1/orders',
      host: 'api.staging.acme.dev',
      environment: { id: 'e1', name: 'Staging', color: 'amber' },
      query: [],
      headers: [{ name: 'Content-Type', value: 'application/json', masked: false }],
      auth: null,
      body: { contentType: 'application/json', text: body, truncated: false, form: null },
      variables: [],
      credentials: [],
      followRedirects: false,
      timeoutSeconds: 30,
      kept: [],
      inputs: [],
      reviewOffered: false,
      reviewResult: false,
    },
    reviewOffered: false,
    reviewResult: false,
  });
}

/** A db.query response held for review, and the control that answers its rows. */
export function responseReview() {
  const [item] = contract<ApprovalItem[]>('dbmcp-preview', 'ApprovalsService.List');
  if (!item) throw new Error('contract has no item');
  return {
    item: liveItem(item),
    control: [
      {
        channel: IPC.dbMcpPendingResponse,
        response: contract('dbmcp-preview', 'DbMcpService.PendingResponse'),
      },
    ],
  };
}
