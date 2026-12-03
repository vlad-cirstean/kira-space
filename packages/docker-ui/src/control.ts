import type { TerminalEvent } from '@shared/protocol/events';
import { on, trust, unwrap, windowKey } from '@workbench/bridge/rpc';
import type { TerminalsControl } from '@workbench/state/createTerminalsStore';
import {
  DOCKER_CHANNEL,
  type DockerChangedEvent,
  type DockerContainer,
  type DockerContainerDetail,
  type DockerContainerSize,
  type DockerContextInfo,
  type DockerDiskUsage,
  type DockerEditSpec,
  type DockerImage,
  type DockerLogsEvent,
  type DockerNetwork,
  type DockerRecreateArgs,
  type DockerRecreateResult,
  type DockerRestoreResult,
  type DockerRestoreState,
  type DockerStatsEvent,
  type DockerStatus,
  type DockerUpdateArgs,
  type DockerUpdateResult,
  type DockerVolume,
  type InspectKind,
  type LogsOpenOptions,
} from './wire';

/** The generated `@bindings/dockerservice.js` module's shape — the app passes its own. */
export interface DockerBindings {
  Status(a: { refresh: boolean }): Promise<unknown>;
  Contexts(): Promise<unknown>;
  UseContext(a: { name: string }): Promise<unknown>;
  Containers(a: { all: boolean }): Promise<unknown>;
  Images(): Promise<unknown>;
  Volumes(): Promise<unknown>;
  Networks(): Promise<unknown>;
  InspectContainer(a: { id: string }): Promise<unknown>;
  Inspect(a: { kind: string; id: string }): Promise<unknown>;
  DiskUsage(): Promise<unknown>;
  ContainerSize(a: { id: string }): Promise<unknown>;
  ContainerEditSpec(a: { id: string }): Promise<unknown>;
  UpdateContainer(a: DockerUpdateArgs): Promise<unknown>;
  RecreateContainer(a: DockerRecreateArgs): Promise<unknown>;
  Start(a: { id: string }): Promise<void>;
  Stop(a: { id: string }): Promise<void>;
  Restart(a: { id: string }): Promise<void>;
  RestoreState(): Promise<unknown>;
  RestoreContainers(a: { engineId: string; ids: string[] }): Promise<unknown>;
  RestoreDismiss(a: { engineId: string }): Promise<void>;
  Watch(a: { windowKey: string }): Promise<void>;
  Unwatch(a: { windowKey: string }): Promise<void>;
  StatsSubscribe(a: { windowKey: string; ids: string[] }): Promise<void>;
  StatsUnsubscribe(a: { windowKey: string }): Promise<void>;
  LogsOpen(a: {
    windowKey: string;
    streamId: string;
    containerId: string;
    tail: number;
    timestamps: boolean;
    follow: boolean;
  }): Promise<void>;
  LogsClose(a: { streamId: string }): Promise<void>;
  ExecOpen(a: {
    windowKey: string;
    terminalId: string;
    containerId: string;
    cols: number;
    rows: number;
  }): Promise<unknown>;
  ExecWrite(a: { terminalId: string; data: string }): Promise<void>;
  ExecResize(a: { terminalId: string; cols: number; rows: number }): Promise<void>;
  ExecClose(a: { terminalId: string }): Promise<void>;
}

export interface DockerControl {
  status(refresh: boolean): Promise<DockerStatus>;
  contexts(): Promise<DockerContextInfo[]>;
  useContext(name: string): Promise<DockerStatus>;
  containers(all: boolean): Promise<DockerContainer[]>;
  images(): Promise<DockerImage[]>;
  volumes(): Promise<DockerVolume[]>;
  networks(): Promise<DockerNetwork[]>;
  inspectContainer(id: string): Promise<DockerContainerDetail>;
  inspect(kind: InspectKind, id: string): Promise<{ raw: string }>;
  diskUsage(): Promise<DockerDiskUsage>;
  containerSize(id: string): Promise<DockerContainerSize>;
  editSpec(id: string): Promise<DockerEditSpec>;
  updateContainer(args: DockerUpdateArgs): Promise<DockerUpdateResult>;
  recreateContainer(args: DockerRecreateArgs): Promise<DockerRecreateResult>;
  start(id: string): Promise<void>;
  stop(id: string): Promise<void>;
  restart(id: string): Promise<void>;
  restoreState(): Promise<DockerRestoreState>;
  restoreContainers(engineId: string, ids: string[]): Promise<DockerRestoreResult>;
  restoreDismiss(engineId: string): Promise<void>;
  watch(): Promise<void>;
  unwatch(): Promise<void>;
  statsSubscribe(ids: string[]): Promise<void>;
  statsUnsubscribe(): Promise<void>;
  logsOpen(opts: LogsOpenOptions): Promise<void>;
  logsClose(streamId: string): Promise<void>;
  onChanged(cb: (e: DockerChangedEvent) => void): () => void;
  onStatus(cb: (s: DockerStatus) => void): () => void;
  onStats(cb: (e: DockerStatsEvent) => void): () => void;
  onLogs(cb: (e: DockerLogsEvent) => void): () => void;
  onRestore(cb: (s: DockerRestoreState) => void): () => void;
  /** Exec sessions through the terminal stack: `terminalOpen`'s id is looked up in
   * `execContainers`. */
  exec: TerminalsControl;
}

export function createDockerControl(
  b: DockerBindings,
  execContainers: Map<string, string>,
): DockerControl {
  const list = <T>(p: Promise<unknown>): Promise<T[]> =>
    unwrap(p).then((r) => trust<T[] | null>(r) ?? []);

  const exec: TerminalsControl = {
    terminalDefaultCwd: async () => ({ path: '' }),
    onTerminal: (cb) => on<TerminalEvent>(DOCKER_CHANNEL.exec, cb),
    terminalOpen: async (terminalId, _cwd, cols, rows) => {
      const containerId = execContainers.get(terminalId);
      if (!containerId) throw new Error(`no container registered for exec session ${terminalId}`);
      return trust<{ shell: string }>(
        await unwrap(b.ExecOpen({ windowKey, terminalId, containerId, cols, rows })),
      );
    },
    terminalWrite: (terminalId, data) => unwrap(b.ExecWrite({ terminalId, data })),
    terminalResize: (terminalId, cols, rows) => unwrap(b.ExecResize({ terminalId, cols, rows })),
    terminalClose: (terminalId) => {
      execContainers.delete(terminalId);
      return unwrap(b.ExecClose({ terminalId }));
    },
  };

  return {
    status: (refresh) => unwrap(b.Status({ refresh })).then((r) => trust<DockerStatus>(r)),
    contexts: () => list<DockerContextInfo>(b.Contexts()),
    useContext: (name) => unwrap(b.UseContext({ name })).then((r) => trust<DockerStatus>(r)),
    containers: (all) => list<DockerContainer>(b.Containers({ all })),
    images: () => list<DockerImage>(b.Images()),
    volumes: () => list<DockerVolume>(b.Volumes()),
    networks: () => list<DockerNetwork>(b.Networks()),
    inspectContainer: (id) =>
      unwrap(b.InspectContainer({ id })).then((r) => trust<DockerContainerDetail>(r)),
    inspect: (kind, id) => unwrap(b.Inspect({ kind, id })).then((r) => trust<{ raw: string }>(r)),
    diskUsage: () => unwrap(b.DiskUsage()).then((r) => trust<DockerDiskUsage>(r)),
    containerSize: (id) =>
      unwrap(b.ContainerSize({ id })).then((r) => trust<DockerContainerSize>(r)),
    editSpec: (id) => unwrap(b.ContainerEditSpec({ id })).then((r) => trust<DockerEditSpec>(r)),
    updateContainer: (args) =>
      unwrap(b.UpdateContainer(args)).then((r) => trust<DockerUpdateResult>(r)),
    recreateContainer: (args) =>
      unwrap(b.RecreateContainer(args)).then((r) => trust<DockerRecreateResult>(r)),
    start: (id) => unwrap(b.Start({ id })),
    stop: (id) => unwrap(b.Stop({ id })),
    restart: (id) => unwrap(b.Restart({ id })),
    restoreState: () => unwrap(b.RestoreState()).then((r) => trust<DockerRestoreState>(r)),
    restoreContainers: (engineId, ids) =>
      unwrap(b.RestoreContainers({ engineId, ids })).then((r) => trust<DockerRestoreResult>(r)),
    restoreDismiss: (engineId) => unwrap(b.RestoreDismiss({ engineId })),
    watch: () => unwrap(b.Watch({ windowKey })),
    unwatch: () => unwrap(b.Unwatch({ windowKey })),
    statsSubscribe: (ids) => unwrap(b.StatsSubscribe({ windowKey, ids })),
    statsUnsubscribe: () => unwrap(b.StatsUnsubscribe({ windowKey })),
    logsOpen: (opts) => unwrap(b.LogsOpen({ windowKey, ...opts })),
    logsClose: (streamId) => unwrap(b.LogsClose({ streamId })),
    onChanged: (cb) => on<DockerChangedEvent>(DOCKER_CHANNEL.changed, cb),
    onStatus: (cb) => on<DockerStatus>(DOCKER_CHANNEL.status, cb),
    onStats: (cb) => on<DockerStatsEvent>(DOCKER_CHANNEL.stats, cb),
    onLogs: (cb) => on<DockerLogsEvent>(DOCKER_CHANNEL.logs, cb),
    onRestore: (cb) => on<DockerRestoreState>(DOCKER_CHANNEL.restore, cb),
    exec,
  };
}
