/** A database op as the merged op log carries it, with the Space fields a fixture omits. */
export function dbOp(record: Record<string, unknown>): Record<string, unknown> {
  return {
    category: 'db',
    durationMs: null,
    connectionId: null,
    tabId: null,
    rows: null,
    commandTruncated: false,
    path: null,
    command: null,
    error: null,
    module: 'database',
    trigger: record.source ?? 'user',
    subject: '',
    repoRoot: '',
    repoName: '',
    taskId: '',
    parentId: '',
    background: false,
    repeat: 1,
    steps: [],
    stepsDropped: 0,
    cancellable: record.status === 'running',
    ...record,
  };
}

/** A Space git op as the op log carries it; the record gives the fields that differ. */
export function gitOp(record: Record<string, unknown>): Record<string, unknown> {
  return {
    category: 'git',
    durationMs: null,
    connectionId: null,
    tabId: null,
    rows: null,
    commandTruncated: false,
    path: null,
    command: null,
    module: 'git',
    trigger: 'user',
    source: 'Kira Space',
    repoRoot: '/work/alpha',
    repoName: 'alpha',
    subject: '',
    taskId: '',
    parentId: '',
    background: false,
    repeat: 1,
    steps: [],
    stepsDropped: 0,
    error: null,
    command: null,
    connectionId: null,
    tabId: null,
    rows: null,
    commandTruncated: false,
    path: null,
    cancellable: record.status === 'running',
    ...record,
  };
}

/**
 * Contract ops with the masked id and start time given real values; an empty start cannot format.
 */
export function unmaskedOps(ops: Record<string, unknown>[]): Record<string, unknown>[] {
  return ops.map((op, i) => ({
    ...op,
    id: op.id || `op-contract-${i}`,
    startedAt: op.startedAt || '2026-01-01T00:00:00.000Z',
  }));
}
