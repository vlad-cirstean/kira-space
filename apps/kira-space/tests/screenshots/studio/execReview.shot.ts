import type { ApprovalItem } from '@shared/domain/approvals';
import { CAPTURE_LAUNCH, CAPTURE_NOW } from '@workbench/testing/screenshots/capture';
import { captureCrop } from '@workbench/testing/screenshots/crop';
import { liveItem } from '@workbench/testing/ui/approvals';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import { expect, studioTest, test } from '../../ui/fixtures';
import { openSettings } from '../../ui/studio/support/settings';
import { seedApprovals } from '../../ui/support/approvals';
import { contract } from '../../ui/support/contract';
import { IPC } from '../../ui/support/ipcChannels';
import { STORY, STORY_LAUNCH, storyBoard, storyDbAudit } from '../support/buildStory';
import { expandApprovalsDialog } from '../support/shoot';
import { API_ENV, API_HOST } from '../support/storyApi';

// P769: review crops of the exec tool: approval cards for the
// read and write cases, refusal audit entries for the refused ones. Not a site shot: output is
// /screenshots/crop/exec-review-<kind>-<case>-<tool>.webp. Run by `bun run screenshots -- execReview`.

type Rec = Record<string, unknown>;
const t = (id: string) => `[data-testid="${id}"]`;
const TALL = { ...STORY_LAUNCH, viewport: { width: 1024, height: 1100 } } as const;
const STAGING = 'acme-staging';
const SERVER = 'https://staging.k8s.acme.example:6443';
const ORIGIN = `https://${API_HOST}`;
const origin = {
  client: 'Claude Code 2.1.318',
  cwd: '',
  source: '',
  step: 'Implement',
  task: STORY.taskTitle,
};

const execDocker = () => contract<ApprovalItem>('dbmcp-exec-cli', 'dockerRunMount');
const execGh = () => contract<ApprovalItem>('dbmcp-exec-cli', 'ghMerge');
const execDockerRm = () => contract<ApprovalItem>('dbmcp-exec-cli', 'dockerRmForce');
const execCurl = () => contract<ApprovalItem>('dbmcp-exec', 'curlWrite');

// A kubectl card from the flow contract, its context and server rewritten for the story.
function kubectlItem(id: string, scenario: string): ApprovalItem {
  const text = JSON.stringify(contract<ApprovalItem>('dbmcp-exec', scenario)).replaceAll(
    'kind-dev',
    STAGING,
  );
  const base = JSON.parse(text) as ApprovalItem;
  const target = { ...base.target, location: SERVER } as ApprovalItem['target'];
  return liveItem(
    {
      ...base,
      id: `exec.run:${id}`,
      origin,
      target,
      payload: { ...(base.payload as Rec), server: SERVER },
    } as ApprovalItem,
    1800,
    CAPTURE_NOW,
  );
}

// The curl stage's view from the contract, with the story method, URL and body swapped in.
function curlStage(method: 'GET' | 'POST') {
  const stage = (execCurl().payload as { stage: { view: { tokens: Rec[] } } }).stage;
  const url = method === 'GET' ? `${ORIGIN}/v1/exports/exp-2026-09` : `${ORIGIN}/v1/exports`;
  const tokens = stage.view.tokens
    .filter((tk) => method === 'POST' || (tk.kind !== 'body' && tk.text !== '--json'))
    .map((tk, i, all) => {
      if (tk.kind === 'value' && all[i - 1]?.text === '-X') return { ...tk, text: method };
      if (tk.kind === 'arg' && all[i - 1]?.kind === 'value') return { ...tk, text: url };
      if (tk.kind === 'body') return { ...tk, text: `'{"month":"2026-09"}'` };
      return tk;
    });
  const raw = tokens.reduce(
    (acc, tk, i) => `${acc}${i > 0 && !tk.join ? ' ' : ''}${tk.text as string}`,
    '',
  );
  return { raw, view: { raw, tokens, fields: [] } };
}

function curlItem(id: string, method: 'GET' | 'POST'): ApprovalItem {
  const base = execCurl();
  const req = (base.payload as Rec).request as Rec;
  const effect = method === 'GET' ? 'read' : 'write';
  const { raw: curlRaw, view: curlView } = curlStage(method);
  const url = method === 'GET' ? `${ORIGIN}/v1/exports/exp-2026-09` : `${ORIGIN}/v1/exports`;
  const body =
    method === 'GET'
      ? null
      : {
          contentType: 'application/json',
          form: null,
          text: '{"month":"2026-09"}',
          truncated: false,
        };
  return liveItem(
    {
      ...base,
      id: `exec.run:${id}`,
      origin,
      target: {
        color: 'green',
        kind: 'http',
        location: API_ENV.name,
        name: API_HOST,
        readOnly: false,
      },
      operation: { class: effect, tone: effect === 'read' ? 'neutral' : 'caution' },
      payload: {
        ...(base.payload as Rec),
        effect,
        declared: effect,
        stage: { binary: 'curl', raw: curlRaw, view: curlView },
        request: {
          ...req,
          method,
          url,
          host: API_HOST,
          body,
          kept: [],
          headers: [{ masked: true, name: 'Authorization', value: 'Bearer ••••' }],
        },
      },
    } as ApprovalItem,
    1800,
    CAPTURE_NOW,
  );
}

const kubectlRead = (): ApprovalItem => kubectlItem('story-read', 'readCard');
const kubectlWrite = (): ApprovalItem => kubectlItem('story-write', 'scale');
// P778: an unsupported kubectl command with notes on its risky flags.
const kubectlOutsideNotes = (): ApprovalItem => kubectlItem('story-outside', 'outsideNotes');
// P778: a git worktree remove, from the ADE flow contract.
const gitRemove = (): ApprovalItem =>
  cliCard(
    contract<ApprovalItem>('ade-git-exec', 'ApprovalsService.List#worktreeRemove'),
    'story-git',
  );

// P774: docker and gh cards from the flow contract, with the story origin.
const cliCard = (base: ApprovalItem, id: string): ApprovalItem =>
  liveItem({ ...base, id: `exec.run:${id}`, origin } as ApprovalItem, 1800, CAPTURE_NOW);
const dockerRun = (): ApprovalItem => cliCard(execDocker(), 'story-docker');
const ghMerge = (): ApprovalItem => cliCard(execGh(), 'story-gh');
// P795: a destructive docker rm -f, to show the error pills and hints.
const dockerRm = (): ApprovalItem => cliCard(execDockerRm(), 'story-docker-rm');

// P795 Part 3: an outside docker rm with a short flag, whose note sits on the -f line.
const outsideShort = (): ApprovalItem =>
  cliCard(contract<ApprovalItem>('dbmcp-exec-cli', 'outsideShortFlag'), 'story-outside-short');

// P795 Part 2: a kubectl get with flags in reverse of the card order, and a gh api with a field and paginate.
const kubectlGet = (): ApprovalItem => kubectlItem('story-get-order', 'cardOrderKubectlGet');
const ghApi = (): ApprovalItem =>
  cliCard(contract<ApprovalItem>('dbmcp-exec-cli', 'cardOrderGhAPI'), 'story-gh-api');

// P769 iter2: a curl write that returns only what its jq filter selects.
const curlSelect = (): ApprovalItem => {
  const base = curlItem('story-select', 'POST');
  return {
    ...base,
    payload: { ...(base.payload as Rec), select: '.items | map(select(.status == "Failed"))' },
  } as ApprovalItem;
};

// P769 iter2: a curl login that keeps its token as a secret.
const curlKeep = (): ApprovalItem => {
  const base = curlItem('story-keep', 'POST');
  return { ...base, payload: { ...(base.payload as Rec), keeps: ['login'] } } as ApprovalItem;
};

const CARDS: {
  id: string;
  item: () => ApprovalItem;
  contains: string;
  raw?: boolean;
  width?: number;
}[] = [
  { id: 'exec-review-kubectl-read-exec', item: kubectlRead, contains: 'Namespace' },
  { id: 'exec-review-kubectl-write-exec', item: kubectlWrite, contains: 'Replicas' },
  { id: 'exec-review-curl-read-exec', item: () => curlItem('story-get', 'GET'), contains: 'GET' },
  {
    id: 'exec-review-curl-write-exec',
    item: () => curlItem('story-post', 'POST'),
    contains: 'POST',
  },
  { id: 'exec-review-select', item: curlSelect, contains: 'Return' },
  { id: 'exec-review-keep', item: curlKeep, contains: 'Keeps' },
  { id: 'exec-review-docker-run', item: dockerRun, contains: 'Mounts' },
  { id: 'exec-review-docker-rm-force', item: dockerRm, contains: 'Effects' },
  { id: 'exec-review-gh-merge', item: ghMerge, contains: 'Merge method' },
  // P795 Part 2: cards whose flag order differs from the card order.
  { id: 'exec-review-kubectl-get', item: kubectlGet, contains: 'Scope' },
  { id: 'exec-review-gh-api', item: ghApi, contains: 'Fields' },
  { id: 'exec-review-git-remove', item: gitRemove, contains: 'worktree remove' },
  {
    id: 'exec-review-kubectl-outside-notes',
    item: kubectlOutsideNotes,
    contains: 'Unclassified',
  },
  // P795 Part 3: reading flow: a short-flag outside note, and a narrow card where notes become popovers.
  { id: 'exec-review-outside-short-flag', item: outsideShort, contains: 'docker' },
  { id: 'exec-review-docker-run-narrow', item: dockerRun, contains: 'Mounts', width: 560 },
  // P778: the raw command opened, for every card that folds it away.
  { id: 'exec-review-kubectl-write-raw', item: kubectlWrite, contains: 'Replicas', raw: true },
  { id: 'exec-review-docker-run-raw', item: dockerRun, contains: 'Mounts', raw: true },
  { id: 'exec-review-gh-merge-raw', item: ghMerge, contains: 'Merge method', raw: true },
  { id: 'exec-review-git-remove-raw', item: gitRemove, contains: 'worktree remove', raw: true },
  {
    id: 'exec-review-curl-write-raw',
    item: () => curlItem('story-post', 'POST'),
    contains: 'POST',
    raw: true,
  },
];

for (const card of CARDS) {
  test(`exec review card: ${card.id}`, async ({ relaunch, consoleErrors }) => {
    const item = card.item();
    const viewport = { ...TALL.viewport, width: card.width ?? TALL.viewport.width };
    const { window: win } = await relaunch({
      ...TALL,
      viewport,
      control: storyBoard(seedApprovals([item])),
    });
    const el = win.locator(`[data-testid="approval-item-${item.id}"]`);
    await expect(el).toContainText(card.contains, { timeout: 20_000 });
    await win.clock.setFixedTime(CAPTURE_NOW + 1000);
    await expandApprovalsDialog(win);
    if (card.raw) await win.locator(t('exec-approval-raw-toggle')).click();
    await captureCrop(win, {
      id: card.id,
      kind: 'floating',
      selector: `[data-testid="approval-item-${item.id}"]`,
      consoleErrors,
    });
  });
}

interface Refusal {
  id: string;
  tool: string;
  connectionName: string;
  statement: string;
  error: string;
}

const REFUSALS: Refusal[] = [
  {
    id: 'exec-review-kubectl-refused-exec',
    tool: 'exec',
    connectionName: STAGING,
    statement: 'kubectl port-forward pod/web-1 8080:80 --context acme-staging',
    error:
      'exec refused: subcommand "port-forward pod/web-1" is not supported. Form: kubectl verbs: get, describe, logs, api-resources, config get-contexts|current-context, top, rollout status|history|restart|pause|resume|undo, apply, scale, delete, exec. Next: rewrite it in the grammar; set outsideSubset only if no form can do the job.',
  },
  {
    id: 'exec-review-curl-refused-exec',
    tool: 'exec',
    connectionName: API_HOST,
    statement: `curl -o out.json --url ${ORIGIN}/v1/exports`,
    error:
      "exec refused: unknown flag -o. Form: curl [-X GET|HEAD|OPTIONS|POST|PUT|PATCH|DELETE] [-H 'Name: value']... [--json JSON] [-d JSON] [-L] [--max-time SECONDS] [--max-filesize BYTES] [--data-urlencode name=value]... [-F name=value]... URL http(s), body JSON unless a non-JSON Content-Type header is given, or form fields. Body and form flags need -X. Redirects are not followed without -L. Next: rewrite it in the grammar; set outsideSubset only if no form can do the job.",
  },
  {
    id: 'exec-review-curl-rule-refused',
    tool: 'exec',
    connectionName: API_HOST,
    statement: `curl -X POST --url ${ORIGIN}/v1/exports --json '{"month":"2026-09"}'`,
    error: `POST ${ORIGIN}/v1/exports is denied by the curl rule "deny curl any verb on ${API_HOST}"`,
  },
  {
    id: 'exec-review-kube-rule-refused',
    tool: 'exec',
    connectionName: STAGING,
    statement: 'kubectl delete pod orders-api-7d9f8c6b5-x2x4k -n orders --context acme-staging',
    error: `kubectl delete on context ${STAGING} (destructive) is denied by the exec rule "deny kubectl delete on ${STAGING}". Nothing ran.`,
  },
];

test('exec review: refusals in the audit trail', async ({ relaunch, consoleErrors }) => {
  const [proto] = storyDbAudit().filter((e) => (e.approvals as unknown[]).length === 0);
  const entries = REFUSALS.map((r, i) => ({
    ...proto,
    id: `x_${i}`,
    tool: r.tool,
    connectionName: r.connectionName,
    statement: r.statement,
    statementLen: r.statement.length,
    error: r.error,
    status: 'refused',
    startedAt: CAPTURE_NOW - (i + 1) * 60_000,
  }));
  const { window: win } = await relaunch({
    ...STORY_LAUNCH,
    viewport: { width: 1024, height: 1400 },
    control: storyBoard([{ channel: IPC.adeTaskDbAudit, response: { entries } }]),
  });
  await win.locator(t('ade-plan')).waitFor();
  await win
    .locator(`${t('ade-card')}[data-task-id="${STORY.taskId}"] ${t('ade-card-head')}`)
    .click();
  await win.locator(t('ade-panel-tab-details')).click();
  await expect(win.locator(t('ade-details-dbaudit-entry'))).toHaveCount(REFUSALS.length);
  for (const [i, r] of REFUSALS.entries()) {
    await captureCrop(win, {
      id: r.id,
      kind: 'floating',
      selector: `${t('ade-details-dbaudit-entry')} >> nth=${i}`,
      consoleErrors,
    });
  }
});

const rule = (
  action: string,
  tool: string,
  verbs: string[],
  targets: string[],
  effects = ['*'],
) => ({
  action,
  tool,
  verbs,
  targets,
  effects,
});

// The Exec settings pane: the CLI list with status, then rules per tool.
for (const [id, file, key] of [
  ['exec-review-rules', 'dbmcp-exec', 'cliList'],
  ['exec-review-cli-list', 'dbmcp-exec-cli', 'cliList'],
  ['exec-review-gh-rule', 'dbmcp-exec-cli', 'cliList'],
] as const) {
  studioTest(`exec review: settings pane ${id}`, async ({ relaunch, consoleErrors }) => {
    const dbMcp = {
      ...defaultSettings.dbMcp,
      execTool: true,
      execRules: [
        rule('deny', 'kubectl', ['delete'], [STAGING]),
        rule('allow', 'kubectl', ['scale'], ['acme-*'], ['write']),
        rule('ask', 'curl', ['POST'], [API_HOST]),
        rule('allow', 'gh', ['pr'], ['github.com/acme/*'], ['write']),
        rule('deny', 'docker', ['rm'], ['prod-*']),
      ],
      execDefaults: { kubectl: { read: 'allow', write: 'ask', destructive: 'deny' } },
    };
    const { window: page } = await relaunch({
      ...CAPTURE_LAUNCH,
      control: [
        { channel: IPC.settingsGetAll, response: { ...defaultSettings, dbMcp } },
        { channel: IPC.connectionsList, response: [] },
        { channel: IPC.apiConfigAgentAccess, response: [] },
        { channel: IPC.dbMcpExecTools, response: contract<unknown>(file, key) },
      ],
    });
    await openSettings(page);
    await page.click(t('settings-section-Studio MCP exec'));
    await expect(page.locator(t('settings-exec-tool-kubectl'))).toBeVisible();
    if (id === 'exec-review-gh-rule')
      await page.locator(t('settings-exec-tool-gh')).scrollIntoViewIfNeeded();
    await captureCrop(page, {
      id,
      kind: 'floating',
      selector: t('settings-dialog'),
      consoleErrors,
    });
  });
}
