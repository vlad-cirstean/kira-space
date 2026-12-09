import type { PaletteColor } from '@shared/domain/color';
import type {
  ScriptRun,
  ScriptRunArgs,
  ScriptRunLogChunk,
  ScriptRunLogPage,
  ScriptRunPreview,
  ScriptRunRestoreChoice,
  ScriptRunRestoreResult,
  ScriptRunRestoreState,
  ScriptRunResumeLaunch,
  ScriptRunStarted,
} from '@shared/domain/scriptRuns';
import type {
  CustomScript,
  CustomScriptFields,
  RunFormResult,
  ScriptCollection,
  ScriptDir,
  ScriptFileProblem,
  ScriptFileView,
  ScriptMcpServerList,
  SecretValues,
} from '@shared/domain/scripts';
import type { SecretStorageStatus } from '@shared/domain/secrets';
import type { ScriptRunTabState, TerminalLaunchKind, TerminalTabState } from '@shared/domain/tabs';
import { type ComputedRef, computed, type InjectionKey, inject } from 'vue';
import type { FormEdit } from '../config/configForm';
import type { TerminalHostDeps } from '../terminal/terminalHost';

// Injected context, since a package cannot import app code. `openTerminalTab` binds the terminal
// workspace itself.

export interface ScriptsSeam {
  records(): readonly CustomScript[];
  collections(): readonly ScriptCollection[];
  /** Run files that are invalid now. */
  problems(): readonly ScriptFileProblem[];
  secretStorage(): SecretStorageStatus;
  create(fields: CustomScriptFields): Promise<CustomScript>;
  remove(id: string): Promise<void>;
  readFile(file: string): Promise<ScriptFileView>;
  /** A file changed since `baseHash` answers E_CONFLICT. */
  saveFile(file: string, text: string, baseHash: string): Promise<ScriptFileView>;
  /** Applies form edits to a draft; writes nothing. */
  form(file: string, text: string, edits: FormEdit[]): Promise<RunFormResult>;
  /** A string saves, null clears, an absent name keeps. Write-only. */
  setSecrets(id: string, values: SecretValues): Promise<void>;
  setScheduleTarget(id: string, taskId: string, branchId: string): Promise<void>;
  reorder(collection: string, ids: string[]): Promise<void>;
  reorderCollections(names: string[]): Promise<void>;
  /** `collection` '' ungroups; `beforeId` null appends; a new name creates the collection. */
  move(id: string, collection: string, beforeId: string | null): Promise<void>;
  /** Renames the collection in every member run file. */
  renameCollection(name: string, newName: string): Promise<void>;
  /** Deletes every run in the collection. */
  removeCollection(name: string): Promise<void>;
}

export interface ScriptRunsSeam {
  /** A task id narrows to that task's runs. */
  list(limit?: number, taskId?: string): Promise<ScriptRun[]>;
  stop(id: string): Promise<void>;
  /** An empty id answers the app home, for an unsaved script. */
  resolveDir(scriptId: string): Promise<ScriptDir>;
  mcpServers(): Promise<ScriptMcpServerList>;
  onChanged(cb: (run: ScriptRun) => void): () => void;
  preview(args: ScriptRunArgs): Promise<ScriptRunPreview>;
  /** A script edited since `hash` answers E_CONFLICT. */
  start(args: ScriptRunArgs, hash: string): Promise<ScriptRunStarted>;
  /** Continues a restart-ended smart run's Claude session as a new run. */
  resume(id: string): Promise<ScriptRunStarted>;
  resumeCommand(runId: string): Promise<ScriptRunResumeLaunch>;
  restoreState(): Promise<ScriptRunRestoreState>;
  /** One outcome each; a failed run stays on the list. */
  restore(items: ScriptRunRestoreChoice[]): Promise<ScriptRunRestoreResult>;
  /** Forgets the list. */
  restoreDismiss(): Promise<void>;
  readLog(id: string, afterSeq: number): Promise<ScriptRunLogPage>;
  onLog(cb: (push: { runId: string; chunks: ScriptRunLogChunk[] }) => void): () => void;
  /** Rejects with the Go validation text. */
  nextFires(cron: string, timezone: string, count?: number): Promise<number[]>;
  /** `secrets` fills secret params the schedule never stores. */
  schedulePreview(scriptId: string, secrets: Record<string, string[]>): Promise<ScriptRunPreview>;
  runScheduleNow(
    scriptId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted>;
  confirmAccept(
    runId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted>;
  confirmDecline(runId: string): Promise<void>;
}

/** `kind` is the tab's launchKind, always explicit, never inferred from `command`. */
export interface TerminalLaunch {
  command: string;
  label: string;
  color: PaletteColor;
  kind: TerminalLaunchKind;
  /** Go runs the stored command in its resolved folder. */
  scriptId?: string;
  /** Single-use token of a parametrised script's or agent launch's env. */
  launchToken?: string;
  /** With `scriptId`, the tab's run key. */
  taskId?: string;
  branchId?: string;
  /** Text an agent prepared: shown in a bar above the terminal, never run on open. */
  prepared?: string;
}

export interface AutomationsModuleContext {
  defaultCwd(): string;
  /** The native folder picker; null when cancelled. */
  chooseFolder(title: string): Promise<string | null>;
  /** `replace` names a tab whose strip slot the new one takes. A tab with a `launch` starts its
   * process now, whether or not Automations is on screen; resolves once the open settles, rejects
   * with the start error. A plain shell starts when its tab first mounts. */
  openTerminalTab(opts: { cwd: string; launch?: TerminalLaunch; replace?: string }): Promise<void>;
  /** `replace` names a tab it takes over. */
  openRunTab(state: ScriptRunTabState, replace?: string): void;
  /** The automations workspace's tabs, in strip order. */
  tabs: {
    list(): readonly { id: string; kind: string; state: unknown }[];
    activate(id: string): void;
    /** Patches a terminal tab's state. */
    patchTerminal(id: string, patch: Partial<TerminalTabState>): void;
  };
  host: TerminalHostDeps;
  scripts: ScriptsSeam;
  runs: ScriptRunsSeam;
  showAutomations(): void;
  showOperations(): void;
}

export const automationsModuleKey: InjectionKey<AutomationsModuleContext> =
  Symbol('automationsModule');

export function useAutomationsModule(): AutomationsModuleContext {
  const ctx = inject(automationsModuleKey);
  if (!ctx) throw new Error('useAutomationsModule: no AutomationsModuleContext provided');
  return ctx;
}

/** Shared `cwd === ''` guard: disabled until the default cwd resolves. */
export function useNewTerminal(): { canOpen: ComputedRef<boolean>; open(): void } {
  const ctx = useAutomationsModule();
  const canOpen = computed(() => ctx.defaultCwd() !== '');
  function open(): void {
    if (!canOpen.value) return;
    void ctx.openTerminalTab({ cwd: ctx.defaultCwd() });
  }
  return { canOpen, open };
}
