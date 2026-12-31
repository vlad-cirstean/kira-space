import type { ApprovalItem } from '@shared/domain/approvals';
import { CAPTURE_LAUNCH, CAPTURE_NOW } from '@workbench/testing/screenshots/capture';
import { liveItem } from '@workbench/testing/ui/approvals';
import { adeBoard, adeFixture, adeV2Control } from '../../ui/support/adeV2';
import { contract } from '../../ui/support/contract';
import type { GitStreamMockArgs } from '../../ui/support/gitStreamMock';
import { repoOpenOk } from '../../ui/support/gitStreamMock';
import { IPC } from '../../ui/support/ipcChannels';
import type { ControlSnapshot } from '../../ui/support/types';

export const STORY = {
  taskId: 'T_bill',
  taskTitle: 'Export orders as CSV',
  workflowName: 'Feature',
  branch: 'feat/orders-csv-export',
  webBranchId: 'b_billdash',
  apiBranchId: 'b_meter',
  connection: 'acme-orders',
  proofSession: 'orders-export',
} as const;

const repo = (id: string, name: string, order: number, color: string) => ({
  id,
  name,
  root: `/Users/ana/code/${name}`,
  repoId: `/Users/ana/code/${name}`,
  sortOrder: order,
  color,
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
});

export const STORY_REPOS = [
  repo('repo-web-app', 'acme-web', 1, 'blue'),
  repo('repo-api', 'acme-api', 2, 'green'),
  repo('repo-mobile', 'acme-mobile', 3, 'violet'),
];

type Rec = Record<string, unknown>;

export function storyBoardFx() {
  return adeBoard((board) => {
    const task = board.tasks.find((t) => t.id === STORY.taskId);
    if (!task) throw new Error('story task missing from the board fixture');
    task.title = STORY.taskTitle;
    task.branchIds = [STORY.apiBranchId, STORY.webBranchId];
    board.branches = board.branches.filter((b) => b.id !== 'b_bill');
    for (const b of board.branches as Rec[]) {
      if (b.id !== STORY.webBranchId && b.id !== STORY.apiBranchId) continue;
      b.name = STORY.branch;
      b.worktree = `~/kira-space-wts/${b.id === STORY.webBranchId ? 'acme-web' : 'acme-api'}/orders-csv-export`;
      b.base = 'main';
      b.baseBranchId = '';
    }
  });
}

const PLAYBOOK_PHASES = ['Plan', 'Implement', 'Test', 'Review'];

const STORY_PLAYBOOK_TEXT = `# ${STORY.workflowName}

Take a task from idea to a reviewed change. Follow the phases in order unless the work calls for another path.

${PLAYBOOK_PHASES.map((p) => `## ${p}\n\nDone when: the ${p.toLowerCase()} phase is finished.\n`).join('\n')}`;

function storyWorkflows() {
  return {
    ...adeFixture<{ dir: string }>('workflows'),
    playbooks: [
      {
        fileName: 'feature.md',
        path: '~/.kira-space/config/workflows/feature.md',
        hash: 'hash-feature.md',
        error: null,
        playbook: { id: 'feature', name: STORY.workflowName, phases: PLAYBOOK_PHASES },
      },
    ],
  };
}

const STORY_SCREEN = [
  '\x1b[1;38;5;208m● Claude Code\x1b[0m  ~/kira-space-wts/acme-api/orders-csv-export',
  '',
  '\x1b[1m> Add the CSV export endpoint for paid orders.\x1b[0m',
  '',
  '● Read(src/orders/exportCsv.ts)',
  '● Bash(bun test src/orders)',
  '  ⎿  \x1b[32m12 pass\x1b[0m  0 fail',
  '',
  '● The endpoint streams one CSV file per month, newest orders first.',
  '',
  '> ',
].join('\r\n');

const storyScreen = () => ({
  data: Buffer.from(STORY_SCREEN).toString('base64'),
  end: Buffer.byteLength(STORY_SCREEN),
  exited: false,
  truncated: false,
});

function storySessions() {
  const fx = adeFixture<{ sessions: { id: string; terminalId: string }[] }>('sessions');
  return {
    sessions: fx.sessions.map((s) => (s.id === 'b1c2' ? { ...s, terminalId: 'term-b1c2' } : s)),
  };
}

export function storyBoard(extra: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  const base: ControlSnapshot[] = [
    { channel: IPC.codeWorkspaceListRepos, response: STORY_REPOS },
    { channel: IPC.adeTaskBoard, response: storyBoardFx() },
    { channel: IPC.adeTaskWorkflows, response: storyWorkflows() },
    {
      channel: IPC.adeTaskPlaybookText,
      response: {
        fileName: 'feature.md',
        path: '~/.kira-space/config/workflows/feature.md',
        hash: 'hash-feature.md',
        text: STORY_PLAYBOOK_TEXT,
      },
    },
    // The task's sessions show on open and claim the running agent's terminal.
    { channel: IPC.adeTaskSessions, response: storySessions() },
    { channel: IPC.terminalClaim, response: storyScreen() },
    { channel: IPC.terminalResize, response: null },
    // The capture popup's branch picker lists candidates on open.
    { channel: IPC.adeTaskCandidateBranches, response: adeFixture('candidates') },
  ];
  const overridden = new Set(extra.map((s) => s.channel));
  return adeV2Control([...base.filter((s) => !overridden.has(s.channel)), ...extra]);
}

export const STORY_LAUNCH = CAPTURE_LAUNCH;

export function storyApprovals(): { write: ApprovalItem; exemption: ApprovalItem } {
  const [write] = contract<ApprovalItem[]>('dbmcp', 'ApprovalsService.List');
  const exemption = contract<ApprovalItem>('dbmcp-expensive-query', 'item');
  if (!write) throw new Error('contract dbmcp has no item');
  const target = {
    color: 'indigo',
    kind: 'postgres',
    location: 'localhost:5432 · orders',
    name: STORY.connection,
    readOnly: false,
  };
  const origin = {
    client: 'Claude Code 2.1.318',
    cwd: '',
    source: '',
    step: 'Implement',
    task: STORY.taskTitle,
  };
  const plan = {
    estimatedRowsRead: 1200,
    issues: [
      {
        code: 'wide-scan',
        message: 'Seq Scan on orders is estimated to read 1,200 rows.',
        severity: 'warn',
      },
    ],
    issuesOmitted: 0,
    overThreshold: false,
    thresholdRows: 5000,
  };
  return {
    write: liveItem(
      {
        ...write,
        id: 'db.query:orders-write',
        target,
        origin,
        payload: {
          ...(write.payload as object),
          statement: "update orders set exported_at = now() where status = 'paid'",
          plan,
        },
      } as ApprovalItem,
      1800,
      CAPTURE_NOW,
    ),
    exemption: liveItem(
      {
        ...exemption,
        id: 'db.exemption:orders-export',
        target,
        origin,
        payload: {
          ...(exemption.payload as object),
          limits: [{ limit: 'expensive_query', max: 5000, measured: 84000, unit: 'rows' }],
          plan: { ...plan, estimatedRowsRead: 84000, overThreshold: true },
          reason: 'The CSV export reads every paid order of the month.',
          statement: "select id, customer_id, total, created_at from orders where status = 'paid'",
        },
      } as ApprovalItem,
      1800,
      CAPTURE_NOW,
    ),
  };
}

export function storyDbAudit(): Rec[] {
  const raw = JSON.stringify(
    contract<{ entries: Rec[] }>('ade-db-audit', 'AdeTaskService.DbAudit#list'),
  )
    .replaceAll('audit db', STORY.connection)
    .replaceAll('quarterly report needs the full table', 'the CSV export reads every paid order')
    .replaceAll('people', 'orders')
    .replaceAll('email', 'status')
    .replaceAll('"Work"', '"Implement"');
  const fx = JSON.parse(raw) as { entries: Rec[] };
  return fx.entries.map((e, i) => {
    const at = CAPTURE_NOW - (i + 1) * 60_000;
    return {
      ...e,
      id: `c_${i}`,
      sessionId: 'sp22',
      startedAt: at,
      durationMs: 12,
      approvals: (e.approvals as Rec[]).map((a, j) => ({
        ...a,
        id: `a_${i}_${j}`,
        raisedAt: at,
        resolvedAt: at + 5,
      })),
    };
  });
}

const HANDOVER_BODIES = {
  spec: 'Spec signed off: export paid orders only, one CSV file per month, newest first.',
  plan: 'Plan agreed: one export endpoint in acme-api, a download button in acme-web. Rows stream, no paging.',
} as const;

interface HandoverFx extends Rec {
  id: string;
}

function storyHandoverDraft(): HandoverFx {
  const board = contract<{ tasks: { handoverDrafts: HandoverFx[] }[] }>(
    'ade-notes',
    'AdeTaskBoard.Board#notes',
  );
  const draft = board.tasks[0]?.handoverDrafts[0];
  if (!draft) throw new Error('contract board has no draft');
  return {
    ...draft,
    id: 'h_draft',
    taskId: STORY.taskId,
    body: HANDOVER_BODIES.plan,
    createdAt: CAPTURE_NOW - 3_600_000,
    updatedAt: CAPTURE_NOW - 3_600_000,
  };
}

export function storyHandovers(): { handovers: Rec[] } {
  const { handovers } = contract<{ handovers: (Rec & { state: string })[] }>(
    'ade-notes',
    'AdeTaskService.Handovers#chain',
  );
  const note = handovers.find((h) => h.state === 'note');
  if (!note) throw new Error('contract chain has no note');
  return {
    handovers: [
      storyHandoverDraft(),
      {
        ...note,
        id: 'h_spec',
        taskId: STORY.taskId,
        body: HANDOVER_BODIES.spec,
        createdAt: CAPTURE_NOW - 2 * 3_600_000,
        updatedAt: CAPTURE_NOW - 2 * 3_600_000,
      },
    ],
  };
}

export function storyBoardWithDraft() {
  const board = storyBoardFx();
  const task = board.tasks.find((t) => t.id === STORY.taskId);
  if (task) {
    task.handoverDrafts = [storyHandoverDraft()];
    task.runs = [];
  }
  return board;
}

const ARTIFACT_CATEGORY: Rec = {
  changeRequest: 'changeRequest',
  issue: 'issue',
  branch: 'branch',
  deployment: 'deployment',
  doc: 'docs',
  link: 'other',
};

const artifact = (id: string, kind: string, title: string, over: Rec = {}): Rec => {
  const row: Rec = {
    createdAt: CAPTURE_NOW - 3_600_000,
    id,
    kind,
    ref: id,
    repo: '',
    sessionId: '',
    source: 'host',
    status: '',
    title,
    url: '',
    ...over,
  };
  const url = String(row.url);
  const host = url ? new URL(url).host : '';
  return {
    ...row,
    category: ARTIFACT_CATEGORY[kind],
    face: {
      host: host || row.repo,
      hostKind: host ? 'web' : row.repo ? 'repo' : '',
      primary: title,
      mono: kind === 'branch',
      secondary: '',
    },
  };
};

export function storyArtifacts(): { artifacts: Rec[]; gaps: Rec[] } {
  return {
    artifacts: [
      artifact('a_pr', 'changeRequest', 'Export orders as CSV', {
        repo: 'acme-api',
        status: 'open',
        url: 'https://forge.test/acme/acme-api/-/merge_requests/41',
      }),
      artifact('a_pr_web', 'changeRequest', 'Export button on the orders page', {
        repo: 'acme-web',
        status: 'open',
        url: 'https://forge.test/acme/acme-web/-/merge_requests/87',
      }),
      artifact('a_issue', 'issue', 'PAY-102', {
        source: 'jira',
        url: 'https://acme.atlassian.net/browse/PAY-102',
      }),
      artifact('a_doc', 'doc', 'CSV format notes', {
        source: 'user',
        url: 'https://wiki.example/orders-csv',
      }),
      artifact('a_branch_api', 'branch', STORY.branch, {
        repo: 'acme-api',
        source: 'git',
        status: 'pushed',
        url: 'https://forge.test/acme/acme-api/-/tree/feat/orders-csv-export',
      }),
      artifact('a_deploy', 'deployment', 'staging', {
        repo: 'acme-api',
        source: 'git',
        status: 'deployed',
      }),
    ],
    gaps: [],
  };
}

const CSV_FILE = 'src/orders/exportCsv.ts';
const SHA = 'a'.repeat(40);

const CODE: Record<number, string> = {
  1: "import { db } from '../db';",
  3: '',
  4: '/** Columns of the orders export, in file order. */',
  5: 'export interface Column {',
  6: '  key: string;',
  7: '  title: string;',
  8: '}',
  9: '',
  10: 'const ORDERS_QUERY = `SELECT id, customer, total, status FROM orders`;',
  11: '',
  12: 'export const COLUMNS = [',
  97: '  const rows = await db.query(ORDERS_QUERY, [month]);',
  98: "  const header = COLUMNS.map((c) => c.title).join(',');",
  99: "  const lines = rows.map((row) => COLUMNS.map((c) => escapeCell(row[c.key])).join(','));",
  100: "  return [header, ...lines].join('\\n');",
  101: '}',
  102: '',
  103: 'export function escapeCell(value: unknown): string {',
};
const CHANGED_100 = `  return \`\${[header, ...lines].join('\\r\\n')}\\r\\n\`;`;

const codeLine = (n: number, changed: boolean) =>
  n === 100 && changed ? CHANGED_100 : (CODE[n] ?? '');

const blob = (changed: boolean) => ({
  kind: 'found',
  content: Array.from({ length: 140 }, (_, i) => codeLine(i + 1, changed)).join('\n'),
});

function storyDiff() {
  const hunk = contract<{ body: { hunks: Rec[] } & Rec } & Rec>(
    'git-review-hunks',
    'git:review.fileDiff#range',
  );
  const text = (line: Rec) => ({
    ...line,
    text: codeLine(
      (line.newLine ?? line.oldLine) as number,
      line.kind === 'add' || line.kind === 'context',
    ),
  });
  return {
    ...hunk,
    path: CSV_FILE,
    body: {
      ...hunk.body,
      hunks: hunk.body.hunks.map((h) => ({
        ...h,
        heading: 'export function toCsv',
        lines: (h.lines as Rec[]).map(text),
      })),
    },
  };
}

const comment = (id: number, over: Rec = {}): Rec => ({
  id: String(id),
  path: CSV_FILE,
  range: { start: 12, end: 12 },
  body: '',
  anchor: 'exact',
  anchorSha: SHA,
  createdAt: CAPTURE_NOW - 3_600_000,
  kind: 'change',
  state: 'open',
  replies: [],
  sentAt: null,
  origin: 'user',
  ...over,
});

const STORY_COMMENTS: Rec[] = [
  comment(1, {
    range: { start: 100, end: 100 },
    body: 'Excel expects CRLF line ends and a trailing newline.',
    state: 'addressed',
    replies: [
      {
        id: 'r4',
        author: 'agent',
        body: 'Switched to CRLF and added the trailing newline.',
        at: 1,
      },
    ],
    sentAt: 1,
  }),
  comment(2, {
    kind: 'question',
    body: 'Do paid orders include refunded ones?',
    state: 'addressed',
    replies: [
      { id: 'r5', author: 'agent', body: 'No. Refunded orders have the status refunded.', at: 1 },
    ],
    sentAt: 1,
  }),
  comment(3, { body: 'Name the columns once, not per row.' }),
];

const REVIEW_FILES = {
  branchTip: SHA,
  mergeBase: 'b'.repeat(40),
  files: [
    {
      change: { kind: 'modified', path: CSV_FILE, similarity: 0 },
      review: { kind: 'none', changedSinceReview: false },
    },
    {
      change: { kind: 'modified', path: 'src/orders/OrdersPage.vue', similarity: 0 },
      review: { kind: 'full', changedSinceReview: false },
    },
    {
      change: { kind: 'added', path: 'src/orders/ExportButton.vue', similarity: 0 },
      review: { kind: 'full', changedSinceReview: false },
    },
  ],
};

export function storyReview(): {
  control: ControlSnapshot[];
  gitStream: GitStreamMockArgs;
} {
  const target = {
    ...adeFixture<{ codeRepoId: string; gitRepoId: string }>('review-target'),
    branch: STORY.branch,
    worktree: '~/kira-space-wts/acme-web/orders-csv-export',
  };
  return {
    control: storyBoard([
      { channel: IPC.adeTaskReviewWindowTarget, response: target },
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      {
        channel: IPC.codeWorkspaceListRepos,
        response: [
          {
            id: target.codeRepoId,
            name: 'acme-web',
            root: '/tmp/acme-web',
            repoId: target.gitRepoId,
            sortOrder: 1,
            color: 'none',
            createdAt: '2026-01-01T00:00:00.000Z',
            hidden: false,
          },
        ],
      },
    ]),
    gitStream: {
      repoId: target.gitRepoId as string,
      extraResults: {
        'review.resolveBase': {
          branch: STORY.branch,
          base: 'main',
          reason: 'override',
          range: { kind: 'ready', commitCount: 3 },
          candidates: [],
        },
        'review.files': REVIEW_FILES,
        'review.session.load': null,
        'repo.open': repoOpenOk({ repoId: target.gitRepoId, root: target.worktree }),
        'file.read': { __sequence: [blob(false), blob(true)] },
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': storyDiff(),
        'review.comment.list': { at: SHA, comments: STORY_COMMENTS },
        'review.comment.setState': { changed: true },
        'changeRequest.reviewState': contract(
          'ade-review-actions',
          'git:changeRequest.reviewState',
        ),
        'changeRequest.submitReview': contract(
          'ade-review-actions',
          'git:changeRequest.submitReview',
        ),
      },
    },
  };
}

const PROOF_ID = 'orders-export';
const HOUR = 3_600_000;
const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

const proofStepFx = (base: string, key: string, ordinal: number, patch: Rec = {}): Rec => ({
  ...contract<Rec>(base, `ProofService.Step#${key}`),
  ordinal,
  ...patch,
});

const exportsPerDay = (counts: number[]): string =>
  [
    '| day | exports |',
    '| --- | --- |',
    ...DAYS.map((d, i) => `| ${d} | ${counts[i]} |`),
    '',
    '```mermaid',
    'xychart-beta',
    '  title "Exports per day"',
    `  x-axis [${DAYS.join(', ')}]`,
    '  y-axis "exports" 0 --> 600',
    `  bar [${counts.join(', ')}]`,
    '```',
  ].join('\n');

const proofSteps = (): Rec[] => {
  const perDay = [412, 388, 455, 420, 502, 96, 71];
  return [
    proofStepFx('proof', 'table', 1, {
      description: 'Orders in the export',
      query: "select id, status, total, created_at from orders where status = 'paid' limit 8",
      data: {
        columns: [
          { name: 'id', type: 'number' },
          { name: 'status', type: 'text' },
          { name: 'total', type: 'number' },
          { name: 'created_at', type: 'text' },
        ],
        rows: [
          [10482, 'paid', 129.9, '2026-10-26 09:14'],
          [10483, 'paid', 54.0, '2026-10-26 09:31'],
          [10485, 'paid', 18.5, '2026-10-26 10:02'],
          [10488, 'paid', 249.0, '2026-10-26 10:47'],
          [10491, 'paid', 76.25, '2026-10-26 11:20'],
          [10494, 'paid', 33.0, '2026-10-26 11:58'],
          [10496, 'paid', 412.8, '2026-10-26 12:15'],
          [10499, 'paid', 61.4, '2026-10-26 12:40'],
        ],
      },
    }),
    proofStepFx('proof-markdown', 'table-bar', 2, {
      description: 'Exports per day',
      source: 'postgres',
      data: { text: exportsPerDay(perDay) },
    }),
    proofStepFx('proof-markdown', 'flowchart', 3, {
      description: 'Export flow',
      data: {
        text: '```mermaid\nflowchart LR\n  Button[Export button] --> Route[GET /orders.csv]\n  Route --> Query[(orders)]\n  Query --> Csv[CSV file]\n```',
      },
    }),
    proofStepFx('proof', 'keyvalue', 4, {
      description: 'Export summary',
      data: {
        entries: [
          { field: 'rows', value: 84000 },
          { field: 'durationMs', value: 1840 },
          { field: 'fileKb', value: 6120 },
        ],
      },
    }),
  ];
};

const proofSummary = (s: Rec, diff: string): Rec => ({
  bytes: s.bytes,
  description: s.description,
  diff,
  language: s.language,
  ordinal: s.ordinal,
  id: `s${s.ordinal}`,
  originOrdinal: diff === 'added' ? null : s.ordinal,
  source: s.source,
  view: s.view,
});

function proofRev(rev: number, diffs: string[]): Rec {
  return {
    createdAt: CAPTURE_NOW - 3 * HOUR,
    reason: '',
    rev,
    steps: proofSteps().map((s, i) => proofSummary(s, diffs[i] as string)),
  };
}

const CLOSED = CAPTURE_NOW - 2 * HOUR;

export function storyProof(): ControlSnapshot[] {
  const base = contract<Rec>('proof', 'ProofService.Session');
  const id = PROOF_ID;
  const added = ['added', 'added', 'added', 'added'];
  const session: Rec = {
    ...base,
    id,
    taskId: STORY.taskId,
    slug: 'orders-export',
    name: 'Orders export',
    closedAt: CLOSED,
    current: proofRev(1, added),
  };
  const step = (rev: number, s: Rec): ControlSnapshot => ({
    channel: IPC.proofStep,
    args: { sessionId: id, rev, ordinal: s.ordinal },
    response: s,
  });
  return [
    { channel: IPC.proofWindowTarget, response: { sessionId: id } },
    { channel: IPC.proofSession, response: session },
    { channel: IPC.adeTaskBoard, response: storyBoardFx() },
    ...proofSteps().map((s) => step(1, s)),
  ];
}

export function storyProofChain(): ControlSnapshot[] {
  const steps = proofSteps().filter((s) => s.view !== 'markdown');
  return [
    {
      channel: IPC.adeTaskProofs,
      response: {
        proofs: [
          {
            closedAt: CLOSED,
            linkedAt: CLOSED,
            name: 'Orders export',
            proofId: 'P_orders',
            rev: 1,
            sessionId: '',
            slug: 'orders-export',
            steps: steps.map((s) => ({
              description: s.description,
              id: `s${s.ordinal}`,
              ordinal: s.ordinal,
              source: s.source,
              view: s.view,
            })),
            summary: '',
          },
        ],
      },
    },
    { channel: IPC.adeTaskHandovers, ...{ response: storyHandovers() } },
  ];
}
