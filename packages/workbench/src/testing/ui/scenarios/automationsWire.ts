// A mocked answer states only what its test reads. The GPUI client refuses an answer without a
// field Go always sends, so the rest is filled with Go's zero values.

import type { UiPage } from '../driver/api';
import { emitWailsEvent } from '../mockRuntime';
import type { ScenarioTest } from './env';

type Ref = string | ['list', Ref];

/** Per wire type: the fields always sent with their zero value, and the fields holding wire types. */
const SHAPES: Record<string, [Record<string, unknown>, Record<string, Ref>]> = {
  'agentsvc.Info': [
    {
      id: '',
      label: '',
      productLabel: '',
      command: '',
      headlessLabel: '',
      models: [],
      hooks: false,
      usage: false,
    },
    { models: ['list', 'agentsvc.ModelOption'] },
  ],
  'agentsvc.ModelOption': [{ id: '', label: '' }, {}],
  'bridge.ChosenFile': [{ path: '', name: '', size: 0 }, {}],
  'bridge.CollectionSummary': [
    { id: '', name: '', sortOrder: 0, createdAt: '', updatedAt: '', file: '', environment: '' },
    {},
  ],
  'bridge.CollectionsTree': [
    { collections: [], items: [] },
    { collections: ['list', 'bridge.CollectionSummary'], items: ['list', 'model.CollectionItem'] },
  ],
  'bridge.FilesChooseFolderResult': [{ canceled: false, path: null }, {}],
  'bridge.FilesChooseOpenManyResult': [
    { canceled: false, files: [] },
    { files: ['list', 'bridge.ChosenFile'] },
  ],
  'configfs.FormResult': [{ text: '', value: '', problem: null }, { problem: 'configfs.Problem' }],
  'configfs.Problem': [{ line: 0, col: 0, path: '', message: '' }, {}],
  'configfs.ViewProblem': [{ line: 0, message: '' }, {}],
  'docker.ContextInfo': [{ name: '', host: '', description: '', current: false }, {}],
  'docker.Endpoint': [{ context: '', host: '', source: '', secure: false, remote: false }, {}],
  'docker.EngineInfo': [
    {
      version: '',
      apiVersion: '',
      os: '',
      arch: '',
      operatingSystem: '',
      kernelVersion: '',
      cpus: 0,
      memTotal: 0,
      containers: 0,
      running: 0,
      paused: 0,
      stopped: 0,
      images: 0,
    },
    {},
  ],
  'docker.Status': [
    { state: '', endpoint: { context: '', host: '', source: '', secure: false, remote: false } },
    { endpoint: 'docker.Endpoint', engine: 'docker.EngineInfo' },
  ],
  'model.CodeRepo': [
    {
      id: '',
      name: '',
      root: '',
      repoId: '',
      sortOrder: 0,
      color: '',
      createdAt: '',
      hidden: false,
    },
    {},
  ],
  'model.CollectionItem': [
    {
      id: '',
      collectionId: '',
      parentId: null,
      kind: '',
      name: '',
      sortOrder: 0,
      method: '',
      url: '',
      protocol: '',
      createdAt: '',
      updatedAt: '',
    },
    {},
  ],
  'model.GrpcCallHistoryEntry': [
    {
      id: '',
      itemId: null,
      tabId: '',
      calledAt: '',
      target: '',
      method: '',
      streaming: '',
      environment: '',
      code: 0,
      codeName: '',
      statusMessage: '',
      elapsedMs: 0,
      messageCount: 0,
      messageBytes: 0,
      storedBytes: 0,
    },
    {},
  ],
  'runoutcome.Outcome': [{ status: '', reason: '', source: '', reported: false }, {}],
  'scriptruns.BranchChoice': [{ id: '', label: '', disabled: false, why: '' }, {}],
  'scriptruns.EnvVar': [{ name: '', value: '', secret: false, fromVar: '', saved: false }, {}],
  'scriptruns.LogChunk': [{ seq: 0, stream: '', text: '' }, {}],
  'scriptruns.LogPage': [
    { chunks: [], truncated: false },
    { chunks: ['list', 'scriptruns.LogChunk'] },
  ],
  'scriptruns.Needs': [
    { tasks: [], branches: [] },
    { tasks: ['list', 'scriptruns.TaskChoice'], branches: ['list', 'scriptruns.BranchChoice'] },
  ],
  'scriptruns.Preview': [
    {
      kind: '',
      missing: [],
      blocker: '',
      secretIssue: '',
      dir: { path: '', mode: '', base: '', blocker: '', branch: '', pending: false },
      body: '',
      prompt: [],
      suffix: '',
      env: [],
      envSkipped: [],
      envSecret: false,
      command: '',
      model: '',
      maxBudgetUsd: 0,
      timeout: '',
      tools: [],
      allowedTools: [],
      mcpServers: [],
      hash: '',
      needs: { tasks: [], branches: [] },
      ade: null,
    },
    {
      dir: 'scripts.Dir',
      prompt: ['list', 'scripts.Part'],
      env: ['list', 'scriptruns.EnvVar'],
      needs: 'scriptruns.Needs',
      ade: 'scriptruns.RunAde',
    },
  ],
  'scriptruns.RestoreItem': [
    {
      runId: '',
      scriptId: '',
      scriptName: '',
      color: '',
      kind: '',
      trigger: '',
      taskId: '',
      taskTitle: '',
      branchId: '',
      branchLabel: '',
      cwd: '',
      command: '',
      model: '',
      resume: false,
      params: [],
      endedAt: 0,
      hash: '',
      status: '',
      reason: '',
    },
    { params: ['list', 'scriptruns.RunParam'] },
  ],
  'scriptruns.RestoreOutcome': [
    { runId: '', started: null, code: '', error: '' },
    { started: 'scriptruns.Started' },
  ],
  'scriptruns.RestoreResult': [{ items: [] }, { items: ['list', 'scriptruns.RestoreOutcome'] }],
  'scriptruns.RestoreState': [{ items: [] }, { items: ['list', 'scriptruns.RestoreItem'] }],
  'scriptruns.ResumeLaunch': [{ command: '', token: '' }, {}],
  'scriptruns.Run': [
    {
      id: '',
      scriptId: '',
      scriptName: '',
      color: '',
      kind: '',
      trigger: '',
      state: '',
      terminalId: '',
      cwd: '',
      command: '',
      outcome: null,
      createdAt: 0,
      startedAt: null,
      finishedAt: null,
      model: '',
      sessionId: '',
      provider: '',
      prompt: '',
      params: [],
      tools: { tools: [], allowedTools: [], mcpServers: [] },
      resumedFrom: '',
      resumable: false,
      taskId: '',
      taskTitle: '',
      branchId: '',
      branchLabel: '',
    },
    {
      outcome: 'runoutcome.Outcome',
      params: ['list', 'scriptruns.RunParam'],
      tools: 'scriptruns.RunTools',
    },
  ],
  'scriptruns.RunAde': [{ taskId: '', taskTitle: '', branchId: '', branchLabel: '' }, {}],
  'scriptruns.RunParam': [{ name: '', value: '' }, {}],
  'scriptruns.RunTools': [{ tools: [], allowedTools: [], mcpServers: [] }, {}],
  'scriptruns.Started': [{ runId: '', terminal: null }, { terminal: 'scriptruns.TerminalStart' }],
  'scriptruns.TaskChoice': [{ id: '', title: '' }, {}],
  'scriptruns.TerminalStart': [{ token: '', cwd: '' }, {}],
  'scripts.Collection': [{ name: '', sortOrder: 0 }, {}],
  'scripts.CustomScript': [
    {
      id: '',
      name: '',
      command: '',
      workingDir: '',
      dirMode: '',
      color: '',
      collection: '',
      sortOrder: 0,
      createdAt: '',
      updatedAt: '',
      kind: '',
      params: [],
      smart: null,
      useAdeDir: false,
      schedule: null,
      environment: '',
      mcp: null,
      savedSecrets: [],
    },
    {
      params: ['list', 'scripts.Param'],
      smart: 'scripts.Smart',
      schedule: 'scripts.Schedule',
      mcp: 'scripts.McpAccess',
    },
  ],
  'scripts.Dir': [{ path: '', mode: '', base: '', blocker: '', branch: '', pending: false }, {}],
  'scripts.FileProblem': [{ file: '', id: '', line: 0, message: '', lastGood: false }, {}],
  'scripts.FileView': [
    {
      file: '',
      path: '',
      text: '',
      hash: '',
      problem: null,
      lastGood: false,
      editable: false,
      id: '',
    },
    { problem: 'configfs.ViewProblem' },
  ],
  'scripts.McpAccess': [{ enabled: false, description: '', run: '', mode: '', timeout: '' }, {}],
  'scripts.McpChoice': [{ server: '', allTools: false, tools: [] }, {}],
  'scripts.Param': [
    { name: '', type: '', options: [], default: [], required: false, secret: false },
    {},
  ],
  'scripts.Part': [{ text: '', var: '', value: '' }, {}],
  'scripts.Schedule': [
    {
      cron: '',
      timezone: '',
      enabled: false,
      confirm: false,
      timeout: '',
      params: {},
      taskId: '',
      branchId: '',
    },
    {},
  ],
  'scripts.Smart': [
    {
      model: '',
      maxBudgetUsd: 0,
      noCostCap: false,
      timeout: '',
      tools: [],
      bashPatterns: [],
      mcp: [],
    },
    { mcp: ['list', 'scripts.McpChoice'] },
  ],
  'scripts.Snapshot': [
    {
      dir: '',
      collections: [],
      scripts: [],
      problems: [],
      secretStorage: { available: false, backend: '', insecureFallback: false, reason: null },
    },
    {
      collections: ['list', 'scripts.Collection'],
      scripts: ['list', 'scripts.CustomScript'],
      problems: ['list', 'scripts.FileProblem'],
      secretStorage: 'secrets.Status',
    },
  ],
  'secrets.Status': [{ available: false, backend: '', insecureFallback: false, reason: null }, {}],
  'terminal.DefaultCwdResult': [{ path: '' }, {}],
  'terminal.OpenResult': [{ shell: '' }, {}],
  'windowsvc.EnsureResult': [{ mode: '' }, {}],
};

const ANSWERS: Record<string, Ref> = {
  'kira:agent:info': 'agentsvc.Info',
  'kira:codeWorkspace:listRepos': ['list', 'model.CodeRepo'],
  'kira:collections:list': 'bridge.CollectionsTree',
  'kira:customScripts:create': 'scripts.CustomScript',
  'kira:customScripts:file': 'scripts.FileView',
  'kira:customScripts:form': 'configfs.FormResult',
  'kira:customScripts:list': 'scripts.Snapshot',
  'kira:customScripts:saveFile': 'scripts.FileView',
  'kira:customScripts:setScheduleTarget': 'scripts.CustomScript',
  'kira:customScripts:setSecrets': 'scripts.CustomScript',
  'kira:docker:contexts': ['list', 'docker.ContextInfo'],
  'kira:docker:status': 'docker.Status',
  'kira:files:chooseFolder': 'bridge.FilesChooseFolderResult',
  'kira:files:chooseOpenMany': 'bridge.FilesChooseOpenManyResult',
  'kira:grpcHistory:list': ['list', 'model.GrpcCallHistoryEntry'],
  'kira:scriptRuns:confirmAccept': 'scriptruns.Started',
  'kira:scriptRuns:get': 'scriptruns.Run',
  'kira:scriptRuns:list': ['list', 'scriptruns.Run'],
  'kira:scriptRuns:preview': 'scriptruns.Preview',
  'kira:scriptRuns:readLog': 'scriptruns.LogPage',
  'kira:scriptRuns:resolveDir': 'scripts.Dir',
  'kira:scriptRuns:restore': 'scriptruns.RestoreResult',
  'kira:scriptRuns:restoreState': 'scriptruns.RestoreState',
  'kira:scriptRuns:resume': 'scriptruns.Started',
  'kira:scriptRuns:resumeCommand': 'scriptruns.ResumeLaunch',
  'kira:scriptRuns:runScheduleNow': 'scriptruns.Started',
  'kira:scriptRuns:schedulePreview': 'scriptruns.Preview',
  'kira:scriptRuns:start': 'scriptruns.Started',
  'kira:terminal:defaultCwd': 'terminal.DefaultCwdResult',
  'kira:terminal:open': 'terminal.OpenResult',
  'kira:windows:ensure': 'windowsvc.EnsureResult',
};

function fill(value: unknown, ref: Ref): unknown {
  if (value === null || value === undefined) return value;
  if (Array.isArray(ref)) {
    return Array.isArray(value) ? value.map((item) => fill(item, ref[1])) : value;
  }
  const shape = SHAPES[ref];
  if (!shape || typeof value !== 'object') return value;
  const out: Record<string, unknown> = { ...structuredClone(shape[0]), ...value };
  for (const [name, child] of Object.entries(shape[1])) out[name] = fill(out[name], child);
  return out;
}

const EVENTS: Record<string, Ref> = {
  'kira:scriptRuns:changed': 'scriptruns.Run',
  'kira:customScripts:changed': 'scripts.Snapshot',
};

/** [`emitWailsEvent`] with the payload completed like a mocked answer. */
export function emitComplete(page: UiPage, name: string, data: unknown): Promise<void> {
  const ref = EVENTS[name];
  return emitWailsEvent(page, name, ref ? fill(data, ref) : data);
}

export function completeControl<T extends { channel: string; response?: unknown }>(
  control: readonly T[],
): T[] {
  return control.map((entry) => {
    const ref = ANSWERS[entry.channel];
    return ref && entry.response !== undefined
      ? { ...entry, response: fill(entry.response, ref) }
      : entry;
  });
}

/** `test` whose mocked answers are completed before the app reads them. */
export function wired(test: ScenarioTest): ScenarioTest {
  return (title, body) =>
    test(title, async ({ relaunch }) => {
      await body({
        relaunch: (options) =>
          relaunch({ ...options, control: completeControl(options?.control ?? []) }),
      });
    });
}

/** A `relaunch` that completes its mocked answers, for a spec's own `test.extend`. */
export function completing<
  O extends { control?: readonly { channel: string; response?: unknown }[] },
  R,
>(relaunch: (options?: O) => R): (options?: O) => R {
  return (options) =>
    relaunch({ ...options, control: completeControl(options?.control ?? []) } as unknown as O);
}
