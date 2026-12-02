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
import type { ScriptRunTabState, TerminalLaunchKind } from '@shared/domain/tabs';
import { type ComputedRef, computed, type InjectionKey, inject } from 'vue';
import type { FormEdit } from '../config/configForm';
import type { TerminalHostDeps } from '../terminal/terminalHost';

// The automations module's injected context: AutomationsPanel.vue/AutomationsStart.vue/
// AutomationsNewTab.vue read this instead of an app store (a package cannot import app code).
// `openTerminalTab` binds the app's terminal workspace itself, so shared code never names a
// workspace key.

/** The app's script store, as the panel and its file dialog see it. */
export interface ScriptsSeam {
  records(): readonly CustomScript[];
  collections(): readonly ScriptCollection[];
  /** Run files that are invalid now. */
  problems(): readonly ScriptFileProblem[];
  secretStorage(): SecretStorageStatus;
  /** Writes a new run file from `fields`; the panel opens it for editing. */
  create(fields: CustomScriptFields): Promise<CustomScript>;
  remove(id: string): Promise<void>;
  readFile(file: string): Promise<ScriptFileView>;
  /** `baseHash` is the hash of the text the editor loaded; a file changed since answers E_CONFLICT. */
  saveFile(file: string, text: string, baseHash: string): Promise<ScriptFileView>;
  /** Applies form edits to a draft text and decodes it; nothing is written. */
  form(file: string, text: string, edits: FormEdit[]): Promise<RunFormResult>;
  /** A string saves, null clears, an absent name keeps. Write-only: no read returns a value. */
  setSecrets(id: string, values: SecretValues): Promise<void>;
  /** The ADE task and branch a schedule runs in. */
  setScheduleTarget(id: string, taskId: string, branchId: string): Promise<void>;
  /** Persists one set's order: the ungrouped scripts ('') or one collection's. */
  reorder(collection: string, ids: string[]): Promise<void>;
  reorderCollections(names: string[]): Promise<void>;
  /** Puts a run in a collection ('' ungroups) before `beforeId` (null appends). A new name creates the collection. */
  move(id: string, collection: string, beforeId: string | null): Promise<void>;
  /** Renames the collection in every member run file. */
  renameCollection(name: string, newName: string): Promise<void>;
  /** Deletes every run in the collection. */
  removeCollection(name: string): Promise<void>;
}

/** The run store's bound calls and push channel (ScriptRunsService). */
export interface ScriptRunsSeam {
  /** A task id narrows to that task's runs. */
  list(limit?: number, taskId?: string): Promise<ScriptRun[]>;
  stop(id: string): Promise<void>;
  /** Where a saved script runs; an empty id answers the app home as `base`, for an unsaved script. */
  resolveDir(scriptId: string): Promise<ScriptDir>;
  /** The MCP servers a smart run can tick, and where the list came from. */
  mcpServers(): Promise<ScriptMcpServerList>;
  onChanged(cb: (run: ScriptRun) => void): () => void;
  /** What a run would do, exactly as `start` does it. */
  preview(args: ScriptRunArgs): Promise<ScriptRunPreview>;
  /** `hash` is the preview's; a script edited since answers E_CONFLICT. */
  start(args: ScriptRunArgs, hash: string): Promise<ScriptRunStarted>;
  /** Continues the Claude session of a smart run a restart ended, as a new run. */
  resume(id: string): Promise<ScriptRunStarted>;
  /** The terminal launch that continues a smart run's conversation. */
  resumeCommand(runId: string): Promise<ScriptRunResumeLaunch>;
  /** The runs the last quit or crash ended, each planned against its script as it is now. */
  restoreState(): Promise<ScriptRunRestoreState>;
  /** Starts the confirmed runs; one outcome each, a failed run stays on the list. */
  restore(items: ScriptRunRestoreChoice[]): Promise<ScriptRunRestoreResult>;
  /** Forgets the list. */
  restoreDismiss(): Promise<void>;
  readLog(id: string, afterSeq: number): Promise<ScriptRunLogPage>;
  onLog(cb: (push: { runId: string; chunks: ScriptRunLogChunk[] }) => void): () => void;
  /** Next fire instants (unix ms) of a cron in a timezone; rejects with the Go validation text. */
  nextFires(cron: string, timezone: string, count?: number): Promise<number[]>;
  /** The run a script's schedule would start; `secrets` fills secret params the schedule never stores. */
  schedulePreview(scriptId: string, secrets: Record<string, string[]>): Promise<ScriptRunPreview>;
  runScheduleNow(
    scriptId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted>;
  /** Starts a waiting scheduled run; `hash` is the schedule preview's. */
  confirmAccept(
    runId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted>;
  confirmDecline(runId: string): Promise<void>;
}

/** What a non-plain launch (Claude Code, or a custom script) seeds a terminal tab with. `kind` is
 *  the tab's own launchKind — always given explicitly by the one caller that constructs one, never
 *  left to infer from `command`. */
export interface TerminalLaunch {
  command: string;
  label: string;
  color: PaletteColor;
  kind: TerminalLaunchKind;
  /** Set for a stored script: Go then runs the stored command in its resolved folder. */
  scriptId?: string;
  /** Single-use token of a parametrised script's launch (ScriptRuns Start), or of an agent launch's env (ScriptRuns ResumeCommand). */
  launchToken?: string;
  /** The ADE task and branch a script runs for; with `scriptId`, the tab's run key. */
  taskId?: string;
  branchId?: string;
}

export interface AutomationsModuleContext {
  defaultCwd(): string;
  /** The native folder picker; null when cancelled. */
  chooseFolder(title: string): Promise<string | null>;
  /** `replace` names a tab the new one takes the strip slot of. */
  openTerminalTab(opts: { cwd: string; launch?: TerminalLaunch; replace?: string }): void;
  /** Opens or focuses the tab of one script run by run id; `replace` names a tab it takes over. */
  openRunTab(state: ScriptRunTabState, replace?: string): void;
  /** The automations workspace's tabs, in strip order. */
  tabs: {
    list(): readonly { id: string; kind: string; state: unknown }[];
    activate(id: string): void;
  };
  host: TerminalHostDeps;
  scripts: ScriptsSeam;
  runs: ScriptRunsSeam;
  /** Focuses the Automations module, e.g. from the status bar. */
  showAutomations(): void;
  /** Opens the Operations dock, where finished runs are listed. */
  showOperations(): void;
}

export const automationsModuleKey: InjectionKey<AutomationsModuleContext> =
  Symbol('automationsModule');

export function useAutomationsModule(): AutomationsModuleContext {
  const ctx = inject(automationsModuleKey);
  if (!ctx) throw new Error('useAutomationsModule: no AutomationsModuleContext provided');
  return ctx;
}

/** The one `cwd === ''` guard AutomationsStart.vue and the tab strip's own "+" both use —
 *  disabled while the resolved default cwd (§7.2) isn't known yet. */
export function useNewTerminal(): { canOpen: ComputedRef<boolean>; open(): void } {
  const ctx = useAutomationsModule();
  const canOpen = computed(() => ctx.defaultCwd() !== '');
  function open(): void {
    if (!canOpen.value) return;
    ctx.openTerminalTab({ cwd: ctx.defaultCwd() });
  }
  return { canOpen, open };
}
