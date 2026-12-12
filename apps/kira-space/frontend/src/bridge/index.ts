import * as AdeTaskService from '@bindings/adetaskservice.js';
import * as AgentContextService from '@bindings/agentcontextservice.js';
import * as AgentNotifyService from '@bindings/agentnotifyservice.js';
import * as AgentPortService from '@bindings/agentportservice.js';
import * as AgentSettingsService from '@bindings/agentsettingsservice.js';
import * as AgentUsageService from '@bindings/agentusageservice.js';
import * as AppService from '@bindings/appservice.js';
import * as CaptureService from '@bindings/captureservice.js';
import * as CodeWorkspaceService from '@bindings/codeworkspaceservice.js';
import * as ConfigSyncService from '@bindings/configsyncservice.js';
import * as CustomScriptsService from '@bindings/customscriptsservice.js';
import * as FileHandlersService from '@bindings/filehandlersservice.js';
import * as GitCredentialService from '@bindings/gitcredentialservice.js';
import * as GitHostService from '@bindings/githostservice.js';
import * as HostsService from '@bindings/hostsservice.js';
import * as LinkService from '@bindings/linkservice.js';
import * as MobileAccessService from '@bindings/mobileaccessservice.js';
import * as OpenedFilesService from '@bindings/openedfilesservice.js';
import * as OpsService from '@bindings/opsservice.js';
import * as RepoConfigService from '@bindings/repoconfigservice.js';
import * as ScriptRunsService from '@bindings/scriptrunsservice.js';
import * as SessionRestoreService from '@bindings/sessionrestoreservice.js';
import * as TerminalService from '@bindings/terminalservice.js';
import type { HeadState, ResultOf, ReviewComment } from '@kira/git-ipc';
import type { AgentEvent, AgentSessionsEvent } from '@shared/domain/agent';
import type { PaletteColor } from '@shared/domain/color';
import type { GitCredentialPrompt } from '@shared/domain/git';
import type { HostFields, HostOpView, HostView } from '@shared/domain/hosts';
import type {
  MobileDevice,
  MobilePairingActionResult,
  MobilePairingSnapshot,
  MobileStatus,
  MobileTerminalHold,
} from '@shared/domain/mobile';
import type {
  CodeSearchEvent,
  DiffContent,
  DiffRead,
  EditContent,
  FileContent,
  FileHandlersSetResult,
  FileHandlersStatus,
  FileRead,
  FileStat,
  OpenedFilesTerminalOpenArgs,
  OpenedFilesTerminalResolveArgs,
  OpenedFileTarget,
  RepoSummary,
  SearchRequest,
  WriteFileResult,
} from '@shared/domain/repo';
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
  ScriptDir,
  ScriptFileView,
  ScriptMcpServerList,
  ScriptsSnapshot,
  SecretValues,
} from '@shared/domain/scripts';
import { scriptsSnapshotOf } from '@shared/domain/scripts';
import type {
  SessionRestoreArgs,
  SessionRestoreResult,
  SessionRestoreState,
} from '@shared/domain/sessionRestore';
import { CHANNEL } from '@shared/protocol/events';
import { createOpenExternal } from '@workbench/bridge/openExternal';
import { on, trust, unwrap, windowKey } from '@workbench/bridge/rpc';
import type { FormEdit } from '@workbench/config/configForm';
import { type BoardChange, normalizeBoardEvent } from '../ade/v2/boardEvent';
import type { AgentContextSaveArgs, AgentContextView } from '../ade/v2/context/types';
import type {
  Backup,
  ExportApplyArgs,
  ExportPreview,
  ImportApplyArgs,
  ImportPreview,
  PortProvider,
  PortResult,
  RestoreArgs,
} from '../ade/v2/port/types';
import type {
  AgentSetSecretArgs,
  AgentSettingsSaveArgs,
  AgentSettingsView,
} from '../ade/v2/settings/types';
import type * as V2 from '../ade/v2/wire';
import type { CaptureItem, CaptureResult, HotkeyState } from '../capture/wire';
import { CHANNEL_CAPTURE_ITEM, CHANNEL_CAPTURE_STATUS } from '../capture/wire';
import type {
  ConfigSyncApplyResult,
  ConfigSyncChoice,
  ConfigSyncPreview,
  ConfigSyncStatus,
} from '../configsync/domain';
import { CHANNEL_OPENED_FILES_ARRIVED } from '../openedfiles/wire';
import type {
  RepoConfigFile,
  RepoConfigFileArgs,
  RepoConfigList,
  RepoConfigSaveArgs,
} from '../repo/state/repoConfigTypes';
import type { RepoFormArgs, RepoFormResult } from '../repo/state/repoFormTypes';
import type { AppInfo } from '../state/appInfoDomain';
import type { CliToolsResult } from '../state/cliToolsDomain';
import type { SpaceOpRecord } from '../state/opsDomain';
import { coreControl } from './coreControl';

const spaceControl = {
  customScriptsList: (): Promise<ScriptsSnapshot> =>
    unwrap(CustomScriptsService.List()).then((r) => scriptsSnapshotOf(r)),
  customScriptsCreate: (
    fields: CustomScriptFields,
    secretValues: SecretValues | null,
  ): Promise<CustomScript> =>
    unwrap(CustomScriptsService.Create({ fields, secretValues })).then((r) =>
      trust<CustomScript>(r),
    ),
  customScriptsDelete: (id: string): Promise<void> => unwrap(CustomScriptsService.Delete({ id })),
  customScriptsFile: (file: string): Promise<ScriptFileView> =>
    unwrap(CustomScriptsService.File({ file })).then((r) => trust<ScriptFileView>(r)),
  customScriptsSaveFile: (file: string, text: string, baseHash: string): Promise<ScriptFileView> =>
    unwrap(CustomScriptsService.SaveFile({ file, text, baseHash })).then((r) =>
      trust<ScriptFileView>(r),
    ),
  customScriptsForm: (file: string, text: string, edits: FormEdit[]): Promise<RunFormResult> =>
    unwrap(
      CustomScriptsService.Form({
        file,
        text,
        edits: edits.map((e) => ({ path: e.path, value: e.value ?? null, unset: e.unset })),
      }),
    ).then((r) => trust<RunFormResult>(r)),
  customScriptsSetSecrets: (id: string, values: SecretValues): Promise<CustomScript> =>
    unwrap(CustomScriptsService.SetSecrets({ id, values })).then((r) => trust<CustomScript>(r)),
  customScriptsSetScheduleTarget: (
    id: string,
    taskId: string,
    branchId: string,
  ): Promise<CustomScript> =>
    unwrap(CustomScriptsService.SetScheduleTarget({ id, taskId, branchId })).then((r) =>
      trust<CustomScript>(r),
    ),
  customScriptsReorder: (collection: string, ids: string[]): Promise<void> =>
    unwrap(CustomScriptsService.Reorder({ collection, ids })),
  customScriptsReorderCollections: (names: string[]): Promise<void> =>
    unwrap(CustomScriptsService.ReorderCollections({ names })),
  customScriptsMove: (id: string, collection: string, beforeId: string | null): Promise<void> =>
    unwrap(CustomScriptsService.Move({ id, collection, beforeId })),
  customScriptsRenameCollection: (name: string, newName: string): Promise<void> =>
    unwrap(CustomScriptsService.RenameCollection({ name, newName })),
  customScriptsDeleteCollection: (name: string): Promise<void> =>
    unwrap(CustomScriptsService.DeleteCollection({ name })),
  onCustomScriptsChanged: (cb: (snapshot: ScriptsSnapshot) => void): (() => void) =>
    on(CHANNEL.customScriptsChanged, (r) => cb(scriptsSnapshotOf(r))),

  scriptRunsList: (limit?: number, taskId?: string): Promise<ScriptRun[]> =>
    unwrap(ScriptRunsService.List({ limit: limit ?? 0, taskId: taskId ?? '' })).then((r) =>
      trust<ScriptRun[]>(r ?? []),
    ),
  scriptRunsNextFires: (cron: string, timezone: string, count?: number): Promise<number[]> =>
    unwrap(ScriptRunsService.NextFires({ cron, timezone, count: count ?? 0 })).then((r) =>
      trust<number[]>(r ?? []),
    ),
  scriptRunsStop: (id: string): Promise<void> => unwrap(ScriptRunsService.Stop({ id })),
  scriptRunsResolveDir: (scriptId: string): Promise<ScriptDir> =>
    unwrap(ScriptRunsService.ResolveDir({ scriptId })).then((r) => trust<ScriptDir>(r)),
  scriptRunsMcpServers: (): Promise<ScriptMcpServerList> =>
    unwrap(ScriptRunsService.McpServers()).then((r) => trust<ScriptMcpServerList>(r)),
  onScriptRunsChanged: (cb: (run: ScriptRun) => void): (() => void) =>
    on(CHANNEL.scriptRunsChanged, (r) => cb(trust<ScriptRun>(r))),
  scriptRunsPreview: (args: ScriptRunArgs): Promise<ScriptRunPreview> =>
    unwrap(ScriptRunsService.Preview({ ...args, listTasks: args.listTasks ?? false })).then((r) =>
      trust<ScriptRunPreview>(r),
    ),
  scriptRunsStart: (args: ScriptRunArgs, hash: string): Promise<ScriptRunStarted> =>
    unwrap(ScriptRunsService.Start({ ...args, listTasks: args.listTasks ?? false, hash })).then(
      (r) => trust<ScriptRunStarted>(r),
    ),
  scriptRunsResume: (id: string): Promise<ScriptRunStarted> =>
    unwrap(ScriptRunsService.Resume({ id })).then((r) => trust<ScriptRunStarted>(r)),
  scriptRunsRestoreState: (): Promise<ScriptRunRestoreState> =>
    unwrap(ScriptRunsService.RestoreState()).then((r) => trust<ScriptRunRestoreState>(r)),
  scriptRunsRestore: (items: ScriptRunRestoreChoice[]): Promise<ScriptRunRestoreResult> =>
    unwrap(ScriptRunsService.Restore({ items })).then((r) => trust<ScriptRunRestoreResult>(r)),
  scriptRunsRestoreDismiss: (): Promise<void> => unwrap(ScriptRunsService.RestoreDismiss()),
  sessionRestoreState: (): Promise<SessionRestoreState> =>
    unwrap(SessionRestoreService.State()).then((r) => trust<SessionRestoreState>(r)),
  sessionRestoreClaim: (): Promise<boolean> => unwrap(SessionRestoreService.Claim()),
  sessionRestoreRestore: (args: SessionRestoreArgs): Promise<SessionRestoreResult> =>
    unwrap(SessionRestoreService.Restore(args)).then((r) => trust<SessionRestoreResult>(r)),
  sessionRestoreClose: (): Promise<void> => unwrap(SessionRestoreService.Close()),
  scriptRunsResumeCommand: (runId: string): Promise<ScriptRunResumeLaunch> =>
    unwrap(ScriptRunsService.ResumeCommand({ runId })).then((r) => trust<ScriptRunResumeLaunch>(r)),
  scriptRunsReadLog: (id: string, afterSeq: number): Promise<ScriptRunLogPage> =>
    unwrap(ScriptRunsService.ReadLog({ id, afterSeq })).then((r) => {
      const page = trust<Partial<ScriptRunLogPage>>(r);
      return { chunks: page.chunks ?? [], truncated: page.truncated ?? false };
    }),
  onScriptRunLog: (
    cb: (push: { runId: string; chunks: ScriptRunLogChunk[] }) => void,
  ): (() => void) =>
    on(CHANNEL.scriptRunLog, (r) => cb(trust<{ runId: string; chunks: ScriptRunLogChunk[] }>(r))),
  scriptRunsSchedulePreview: (
    scriptId: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunPreview> =>
    unwrap(ScriptRunsService.SchedulePreview({ scriptId, secrets })).then((r) =>
      trust<ScriptRunPreview>(r),
    ),
  scriptRunsRunScheduleNow: (
    scriptId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted> =>
    unwrap(ScriptRunsService.RunScheduleNow({ scriptId, hash, secrets })).then((r) =>
      trust<ScriptRunStarted>(r),
    ),
  scriptRunsConfirmAccept: (
    runId: string,
    hash: string,
    secrets: Record<string, string[]>,
  ): Promise<ScriptRunStarted> =>
    unwrap(ScriptRunsService.ConfirmAccept({ runId, hash, secrets })).then((r) =>
      trust<ScriptRunStarted>(r),
    ),
  scriptRunsConfirmDecline: (runId: string): Promise<void> =>
    unwrap(ScriptRunsService.ConfirmDecline({ id: runId })),

  openExternal: createOpenExternal((url) => unwrap(LinkService.OpenExternal({ url }))),
  appInfo: (): Promise<AppInfo> => unwrap(AppService.Info()).then((r) => trust<AppInfo>(r)),
  onCommandPalette: (cb: () => void): (() => void) => on(CHANNEL.commandPalette, cb),
  onViewFind: (cb: () => void): (() => void) => on(CHANNEL.viewFind, cb),
  onReviewCode: (cb: () => void): (() => void) => on(CHANNEL.reviewCode, cb),
  onNew: (cb: () => void): (() => void) => on(CHANNEL.new, cb),
  onNewAlternate: (cb: () => void): (() => void) => on(CHANNEL.newAlternate, cb),
  onImport: (cb: () => void): (() => void) => on(CHANNEL.import, cb),
  onApiEnvironments: (cb: () => void): (() => void) => on(CHANNEL.apiEnvironments, cb),

  gitHostOpenChangeRequestUrl: (url: string): Promise<void> =>
    unwrap(GitHostService.OpenChangeRequestURL({ url })),
  captureWindowItem: (args: { windowKey: string }): Promise<CaptureItem | null> =>
    unwrap(CaptureService.WindowItem(args)).then((r) => trust<CaptureItem | null>(r)),
  captureConfirm: (args: {
    windowKey: string;
    itemId: string;
    title: string;
    day: string | null;
  }): Promise<CaptureResult> =>
    unwrap(CaptureService.Confirm(args)).then((r) => trust<CaptureResult>(r)),
  captureDismiss: (windowKey: string): Promise<void> =>
    unwrap(CaptureService.Dismiss({ windowKey })),
  captureReady: (args: { windowKey: string }): Promise<void> => unwrap(CaptureService.Ready(args)),
  captureStatus: (): Promise<HotkeyState> =>
    unwrap(CaptureService.Status()).then((r) => trust<HotkeyState>(r)),
  onCaptureItem: (cb: (item: CaptureItem) => void): (() => void) => on(CHANNEL_CAPTURE_ITEM, cb),
  onCaptureStatus: (cb: (state: HotkeyState) => void): (() => void) =>
    on(CHANNEL_CAPTURE_STATUS, cb),
  gitHostProviders: (): Promise<V2.HostProviders> =>
    unwrap(GitHostService.Providers()).then((r) => trust<V2.HostProviders>(r)),

  gitCredentialPending: (): Promise<GitCredentialPrompt[]> =>
    unwrap(GitCredentialService.Pending()).then((r) => trust<GitCredentialPrompt[]>(r ?? [])),
  gitCredentialProvide: (requestId: string, secret: string | null): Promise<boolean> =>
    unwrap(GitCredentialService.Provide({ requestId, secret })),
  onGitCredentialChanged: (cb: (prompts: GitCredentialPrompt[]) => void): (() => void) =>
    on(CHANNEL.gitCredential, cb),
  // The Mobile access pane and the phone pairing prompt.
  mobileStatus: (): Promise<MobileStatus> =>
    unwrap(MobileAccessService.Status()).then((r) => trust<MobileStatus>(r)),
  mobileSetEnabled: (enabled: boolean): Promise<MobileStatus> =>
    unwrap(MobileAccessService.SetEnabled({ enabled })).then((r) => trust<MobileStatus>(r)),
  mobileSetPort: (port: number): Promise<MobileStatus> =>
    unwrap(MobileAccessService.SetPort({ port })).then((r) => trust<MobileStatus>(r)),
  mobileTrustNetwork: (): Promise<MobileStatus> =>
    unwrap(MobileAccessService.TrustCurrentNetwork()).then((r) => trust<MobileStatus>(r)),
  mobileForgetNetwork: (): Promise<MobileStatus> =>
    unwrap(MobileAccessService.ForgetNetwork()).then((r) => trust<MobileStatus>(r)),
  mobileSetAgentInput: (enabled: boolean): Promise<MobileStatus> =>
    unwrap(MobileAccessService.SetAgentInputEnabled({ enabled })).then((r) =>
      trust<MobileStatus>(r),
    ),
  mobileSetDevicePermissions: (id: string, write: boolean, agentInput: boolean): Promise<void> =>
    unwrap(MobileAccessService.SetDevicePermissions({ id, write, agentInput })),
  mobileDevices: (): Promise<MobileDevice[]> =>
    unwrap(MobileAccessService.Devices()).then((r) => trust<MobileDevice[]>(r ?? [])),
  mobileRevoke: (id: string): Promise<void> => unwrap(MobileAccessService.Revoke({ id })),
  mobilePairingPending: (): Promise<MobilePairingSnapshot> =>
    unwrap(MobileAccessService.PendingPairing()).then((r) => trust<MobilePairingSnapshot>(r)),
  mobilePairingApprove: (id: string): Promise<MobilePairingActionResult> =>
    unwrap(MobileAccessService.Approve({ id })).then((r) => trust<MobilePairingActionResult>(r)),
  mobilePairingDeny: (id: string): Promise<MobilePairingActionResult> =>
    unwrap(MobileAccessService.Deny({ id })).then((r) => trust<MobilePairingActionResult>(r)),
  mobileLaunchOpened: (terminalId: string, error: string): Promise<void> =>
    unwrap(MobileAccessService.LaunchOpened({ terminalId, error })),
  mobileTerminalHolds: (): Promise<MobileTerminalHold[]> =>
    unwrap(MobileAccessService.TerminalHolds()).then((r) => trust<MobileTerminalHold[]>(r ?? [])),
  mobileReclaimTerminal: (terminalId: string, cols: number, rows: number): Promise<void> =>
    unwrap(MobileAccessService.ReclaimTerminal({ terminalId, cols, rows })),
  onMobileTerminals: (cb: (holds: MobileTerminalHold[]) => void): (() => void) =>
    on(CHANNEL.mobileTerminals, (holds: MobileTerminalHold[] | null) => cb(holds ?? [])),
  onWindowOpenLaunch: (cb: (event: V2.WindowOpenLaunchEvent) => void): (() => void) =>
    on(CHANNEL.mobileOpenLaunch, cb),
  onMobileStatusChanged: (cb: (status: MobileStatus) => void): (() => void) =>
    on(CHANNEL.mobileStatus, cb),
  onMobileDevicesChanged: (cb: (devices: MobileDevice[]) => void): (() => void) =>
    on(CHANNEL.mobileDevices, cb),
  onMobilePairingChanged: (cb: (snap: MobilePairingSnapshot) => void): (() => void) =>
    on(CHANNEL.mobilePairing, cb),

  // Native code-viewing workspace; a rejected call carries a structured ipcerr that unwrap() turns
  // into a rejection.
  codeWorkspaceListRepos: (): Promise<RepoSummary[]> =>
    unwrap(CodeWorkspaceService.ListRepos()).then((r) => trust<RepoSummary[]>(r ?? [])),
  codeWorkspaceRepoHeads: (
    ids?: string[],
  ): Promise<Array<{ id: string; head: HeadState | null; error?: string }>> =>
    unwrap(CodeWorkspaceService.RepoHeads({ ids: ids ?? null })).then((r) =>
      trust<Array<{ id: string; head: HeadState | null; error?: string }>>(r ?? []),
    ),
  codeWorkspaceRepoWorktreeLinks: (): Promise<
    Array<{ id: string; parentId: string; error?: string }>
  > =>
    unwrap(CodeWorkspaceService.RepoWorktreeLinks()).then((r) =>
      trust<Array<{ id: string; parentId: string; error?: string }>>(r ?? []),
    ),
  codeWorkspaceImportRepo: (path: string): Promise<RepoSummary> =>
    unwrap(CodeWorkspaceService.ImportRepo({ path })).then((r) => trust<RepoSummary>(r)),
  codeWorkspaceRenameRepo: (id: string, name: string): Promise<RepoSummary> =>
    unwrap(CodeWorkspaceService.RenameRepo({ id, name })).then((r) => trust<RepoSummary>(r)),
  codeWorkspaceSetRepoHidden: (id: string, hidden: boolean): Promise<RepoSummary> =>
    unwrap(CodeWorkspaceService.SetRepoHidden({ id, hidden })).then((r) => trust<RepoSummary>(r)),
  codeWorkspaceSetRepoColor: (id: string, color: PaletteColor): Promise<RepoSummary> =>
    unwrap(CodeWorkspaceService.SetRepoColor({ id, color })).then((r) => trust<RepoSummary>(r)),
  codeWorkspaceReorderRepos: (ids: string[]): Promise<RepoSummary[]> =>
    unwrap(CodeWorkspaceService.ReorderRepos({ ids })).then((r) => trust<RepoSummary[]>(r ?? [])),
  codeWorkspaceRemoveRepo: (id: string): Promise<void> =>
    unwrap(CodeWorkspaceService.RemoveRepo({ id })),
  codeWorkspaceReadFile: (id: string, path: string, ifStat?: FileStat): Promise<FileRead> =>
    unwrap(CodeWorkspaceService.ReadFile({ id, path, ifStat })).then((r) => trust<FileRead>(r)),
  codeWorkspaceReadFileForEdit: (id: string, path: string): Promise<EditContent> =>
    unwrap(CodeWorkspaceService.ReadFileForEdit({ id, path })).then((r) => trust<EditContent>(r)),
  codeWorkspaceWriteFile: (
    id: string,
    path: string,
    text: string,
    baseHash: string,
  ): Promise<WriteFileResult> =>
    unwrap(CodeWorkspaceService.WriteFile({ id, path, text, baseHash })).then((r) =>
      trust<WriteFileResult>(r),
    ),

  hostsList: (): Promise<HostView[]> =>
    unwrap(HostsService.List()).then((r) => trust<HostView[]>(r ?? [])),
  onHostsChanged: (cb: (hosts: HostView[]) => void): (() => void) =>
    on(CHANNEL.hostsChanged, (p) => cb(trust<HostView[]>(p ?? []))),
  hostsAdd: (fields: HostFields): Promise<HostView> =>
    unwrap(HostsService.Add(fields)).then((r) => trust<HostView>(r)),
  hostsUpdate: (id: string, fields: HostFields): Promise<HostView> =>
    unwrap(HostsService.Update({ id, ...fields })).then((r) => trust<HostView>(r)),
  hostsRemove: (id: string): Promise<void> => unwrap(HostsService.Remove({ id })),
  hostsBuild: (id: string): Promise<HostView> =>
    unwrap(HostsService.Build({ id })).then((r) => trust<HostView>(r)),
  hostsStart: (id: string): Promise<HostView> =>
    unwrap(HostsService.Start({ id })).then((r) => trust<HostView>(r)),
  hostsStop: (id: string): Promise<HostView> =>
    unwrap(HostsService.Stop({ id })).then((r) => trust<HostView>(r)),
  hostsRecreate: (id: string): Promise<HostView> =>
    unwrap(HostsService.Recreate({ id })).then((r) => trust<HostView>(r)),
  hostsBuildLog: (id: string): Promise<string> => unwrap(HostsService.BuildLog({ id })),
  hostsOps: (id: string): Promise<HostOpView[]> =>
    unwrap(HostsService.Ops({ id })).then((r) => trust<HostOpView[]>(r ?? [])),

  configSyncStatus: (): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.Status()).then((r) => trust<ConfigSyncStatus>(r)),
  onConfigSyncChanged: (cb: (status: ConfigSyncStatus) => void): (() => void) =>
    on(CHANNEL.configSyncChanged, (p) => cb(trust<ConfigSyncStatus>(p))),
  configSyncSetRepo: (args: {
    url: string;
    branch: string;
    windowKey: string;
  }): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.SetRepo(args)).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncRemoveRepo: (): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.RemoveRepo()).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncSetFetchMinutes: (minutes: number): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.SetFetchMinutes({ minutes })).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncSetMode: (module: string, mode: string): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.SetMode({ module, mode })).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncSetDeactivated: (
    module: string,
    unit: string,
    off: boolean,
  ): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.SetDeactivated({ module, unit, off })).then((r) =>
      trust<ConfigSyncStatus>(r),
    ),
  configSyncFetchNow: (): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.FetchNow({ windowKey })).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncPreview: (): Promise<ConfigSyncPreview> =>
    unwrap(ConfigSyncService.Preview()).then((r) => trust<ConfigSyncPreview>(r)),
  configSyncApply: (
    token: string,
    choices: Record<string, ConfigSyncChoice>,
  ): Promise<ConfigSyncApplyResult> =>
    unwrap(ConfigSyncService.Apply({ token, choices })).then((r) =>
      trust<ConfigSyncApplyResult>(r),
    ),
  configSyncDismiss: (sha: string): Promise<ConfigSyncStatus> =>
    unwrap(ConfigSyncService.Dismiss({ sha })).then((r) => trust<ConfigSyncStatus>(r)),
  configSyncRepoSharedText: (path: string): Promise<string> =>
    unwrap(ConfigSyncService.RepoSharedText({ path })).then((r) => trust<string>(r)),
  configSyncOpenReview: (): Promise<void> => unwrap(ConfigSyncService.OpenReview()),
  configSyncCloseReview: (): Promise<void> => unwrap(ConfigSyncService.CloseReview()),
  configSyncIsReviewWindow: (args: { windowKey: string }): Promise<boolean> =>
    unwrap(ConfigSyncService.IsReviewWindow(args)).then((r) => trust<boolean>(r)),

  // External opens: the files window check, its waiting files (once per drain), a standalone file's
  // content.
  openedFilesIsFilesWindow: (args: { windowKey: string }): Promise<boolean> =>
    unwrap(OpenedFilesService.IsFilesWindow(args)).then((r) => trust<boolean>(r)),
  onOpenedFilesArrived: (cb: () => void): (() => void) => on(CHANNEL_OPENED_FILES_ARRIVED, cb),
  openedFilesPending: (): Promise<OpenedFileTarget[]> =>
    unwrap(OpenedFilesService.Pending({ windowKey })).then((r) =>
      trust<OpenedFileTarget[]>(r ?? []),
    ),
  openedFilesRead: (path: string): Promise<FileContent> =>
    unwrap(OpenedFilesService.Read({ path })).then((r) => trust<FileContent>(r)),
  openedFilesWrite: (path: string, text: string, baseHash: string): Promise<WriteFileResult> =>
    unwrap(OpenedFilesService.Write({ path, text, baseHash })).then((r) =>
      trust<WriteFileResult>(r),
    ),
  openedFilesTerminalResolve: (args: OpenedFilesTerminalResolveArgs): Promise<(string | null)[]> =>
    unwrap<{ paths: string[] | null }>(OpenedFilesService.TerminalResolve(args)).then((r) =>
      (r.paths ?? []).map((p) => p || null),
    ),
  openedFilesTerminalOpen: (args: OpenedFilesTerminalOpenArgs): Promise<void> =>
    unwrap(OpenedFilesService.TerminalOpen(args)),

  // Default app for code and data files: live handler status, and the switch.
  fileHandlersStatus: (): Promise<FileHandlersStatus> =>
    unwrap(FileHandlersService.Status()).then((r) => trust<FileHandlersStatus>(r)),
  fileHandlersSet: (exts: string[], on: boolean): Promise<FileHandlersSetResult> =>
    unwrap<{ unrestored: string[] | null }>(FileHandlersService.Set({ exts, on })).then((r) =>
      trust<FileHandlersSetResult>({ unrestored: r.unrestored ?? [] }),
    ),

  // Fire-and-forget: a failed index start/stop must never block opening or leaving a workspace.
  codeWorkspaceOpenWorkspace: (id: string): Promise<void> =>
    unwrap(CodeWorkspaceService.OpenWorkspace({ id })),
  codeWorkspaceCloseWorkspace: (id: string): Promise<void> =>
    unwrap(CodeWorkspaceService.CloseWorkspace({ id })),
  codeWorkspaceReadDiff: (
    id: string,
    path: string,
    gate?: { ifStat?: FileStat; ifHeadOid?: string },
  ): Promise<DiffRead> =>
    unwrap(CodeWorkspaceService.ReadDiff({ id, path, ...gate })).then((r) => trust<DiffRead>(r)),

  onCodeSearch: (cb: (event: CodeSearchEvent) => void): (() => void) => on(CHANNEL.codeSearch, cb),

  // Satisfy `AgentSessionsControl` structurally, no adapter (as `createAgentSessionsStore`
  // documents).
  terminalAgentSessions: (): Promise<AgentSessionsEvent> =>
    unwrap(TerminalService.AgentSessions()).then((r) => trust<AgentSessionsEvent>(r)),
  onAgentSessions: (cb: (event: AgentSessionsEvent) => void): (() => void) =>
    on(CHANNEL.agentSessions, cb),
  onAgentEvent: (cb: (event: AgentEvent) => void): (() => void) => on(CHANNEL.agentEvent, cb),

  // The in-memory git op log's snapshot, cancel and live-update push.
  opsRecent: (limit: number): Promise<SpaceOpRecord[]> =>
    unwrap(OpsService.Recent({ limit })).then((r) => trust<SpaceOpRecord[]>(r ?? [])),
  opsCancel: (opId: string): Promise<void> => unwrap(OpsService.Cancel({ opId })),
  onOpUpdate: (cb: (record: SpaceOpRecord) => void): (() => void) => on(CHANNEL.opUpdate, cb),
  onOpBatch: (cb: (records: SpaceOpRecord[]) => void): (() => void) => on(CHANNEL.opBatch, cb),

  // Payload-free pushes invalidate queries.
  adeTaskBoard: (): Promise<V2.Board> =>
    unwrap(AdeTaskService.Board()).then((r) => trust<V2.Board>(r)),
  adeTaskHistory: (): Promise<V2.HistoryResult> =>
    unwrap(AdeTaskService.History()).then((r) => trust<V2.HistoryResult>(r)),
  adeTaskChangeRequests: (): Promise<V2.ChangeRequestsResult> =>
    unwrap(AdeTaskService.ChangeRequests()).then((r) => trust<V2.ChangeRequestsResult>(r)),
  adeTaskRefresh: (args: V2.RefreshArgs): Promise<V2.RefreshResult> =>
    unwrap(AdeTaskService.Refresh(args)).then((r) => trust<V2.RefreshResult>(r)),
  adeTaskForcePush: (args: V2.BranchArgs): Promise<V2.ForcePushResult> =>
    unwrap(AdeTaskService.ForcePush(args)).then((r) => trust<V2.ForcePushResult>(r)),
  adeTaskCreateTask: (args: V2.CreateTaskArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.CreateTask(args)).then((r) => trust<V2.Task>(r)),
  adeTaskUpdateTask: (args: V2.UpdateTaskArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.UpdateTask(args)).then((r) => trust<V2.Task>(r)),
  adeTaskAddTaskRepo: (args: V2.AddTaskRepoArgs): Promise<V2.Branch> =>
    unwrap(AdeTaskService.AddTaskRepo(args)).then((r) => trust<V2.Branch>(r)),
  adeTaskSetTaskBranch: (args: V2.SetTaskBranchArgs): Promise<V2.Branch> =>
    unwrap(AdeTaskService.SetTaskBranch(args)).then((r) => trust<V2.Branch>(r)),
  adeTaskUpdateTaskRepo: (args: V2.UpdateTaskRepoArgs): Promise<V2.Branch> =>
    unwrap(AdeTaskService.UpdateTaskRepo(args)).then((r) => trust<V2.Branch>(r)),
  adeTaskRemoveTaskBranch: (args: V2.RemoveTaskRowArgs): Promise<void> =>
    unwrap(AdeTaskService.RemoveTaskBranch(args)),
  adeTaskRemoveTaskRepo: (args: V2.RemoveTaskRowArgs): Promise<void> =>
    unwrap(AdeTaskService.RemoveTaskRepo(args)),
  adeTaskCandidateBranches: (args: V2.CandidateBranchesArgs): Promise<V2.CandidateBranchesResult> =>
    unwrap(AdeTaskService.CandidateBranches(args)).then((r) =>
      trust<V2.CandidateBranchesResult>(r),
    ),
  adeTaskAddExistingBranch: (args: V2.AddExistingBranchArgs): Promise<V2.AddExistingBranchResult> =>
    unwrap(AdeTaskService.AddExistingBranch(args)).then((r) =>
      trust<V2.AddExistingBranchResult>(r),
    ),
  adeTaskResolveHostLink: (args: V2.HostLinkArgs): Promise<V2.HostLinkTarget> =>
    unwrap(AdeTaskService.ResolveHostLink(args)).then((r) => trust<V2.HostLinkTarget>(r)),
  adeTaskReadLinkText: (args: V2.LinkTextArgs): Promise<V2.LinkReading> =>
    unwrap(AdeTaskService.ReadLinkText(args)).then((r) => trust<V2.LinkReading>(r)),
  adeTaskAddHostLink: (args: V2.HostLinkArgs): Promise<V2.AddExistingBranchResult> =>
    unwrap(AdeTaskService.AddHostLink(args)).then((r) => trust<V2.AddExistingBranchResult>(r)),
  adeTaskSetPlan: (args: V2.SetPlanArgs): Promise<void> => unwrap(AdeTaskService.SetPlan(args)),
  adeTaskShelveTask: (args: V2.ShelveTaskArgs): Promise<void> =>
    unwrap(AdeTaskService.ShelveTask(args)),
  adeTaskCaptureTask: (args: V2.CaptureTaskArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.CaptureTask(args)).then((r) => trust<V2.Task>(r)),
  adeTaskSetQueuedAfter: (args: V2.SetQueuedAfterArgs): Promise<void> =>
    unwrap(AdeTaskService.SetQueuedAfter(args)),
  repoConfigList: (): Promise<RepoConfigList> =>
    unwrap(RepoConfigService.List()).then((r) => trust<RepoConfigList>(r)),
  repoConfigFile: (args: RepoConfigFileArgs): Promise<RepoConfigFile> =>
    unwrap(RepoConfigService.File(args)).then((r) => trust<RepoConfigFile>(r)),
  repoConfigSaveFile: (args: RepoConfigSaveArgs): Promise<RepoConfigFile> =>
    unwrap(RepoConfigService.SaveFile(args)).then((r) => trust<RepoConfigFile>(r)),
  repoConfigForm: (args: RepoFormArgs): Promise<RepoFormResult> =>
    unwrap(
      RepoConfigService.Form({
        file: args.file,
        text: args.text,
        edits: args.edits.map((e) => ({ path: e.path, value: e.value ?? null, unset: e.unset })),
      }),
    ).then((r) => trust<RepoFormResult>(r)),
  onRepoConfigChanged: (cb: () => void): (() => void) => on(CHANNEL.repoConfigChanged, cb),
  agentContextGet: (): Promise<AgentContextView> =>
    unwrap(AgentContextService.Get()).then((r) => trust<AgentContextView>(r)),
  agentContextSave: (args: AgentContextSaveArgs): Promise<AgentContextView> =>
    unwrap(AgentContextService.Save(args)).then((r) => trust<AgentContextView>(r)),
  onAgentContextChanged: (cb: () => void): (() => void) => on(CHANNEL.agentContextChanged, cb),
  agentSettingsGet: (): Promise<AgentSettingsView> =>
    unwrap(AgentSettingsService.Get()).then((r) => trust<AgentSettingsView>(r)),
  agentSettingsSave: (args: AgentSettingsSaveArgs): Promise<AgentSettingsView> =>
    unwrap(AgentSettingsService.Save(args)).then((r) => trust<AgentSettingsView>(r)),
  agentSettingsSetSecret: (args: AgentSetSecretArgs): Promise<AgentSettingsView> =>
    unwrap(AgentSettingsService.SetSecret(args)).then((r) => trust<AgentSettingsView>(r)),
  agentSettingsDeleteSecret: (name: string): Promise<AgentSettingsView> =>
    unwrap(AgentSettingsService.DeleteSecret({ name })).then((r) => trust<AgentSettingsView>(r)),
  agentPortList: (): Promise<PortProvider[]> =>
    unwrap(AgentPortService.List()).then((r) => trust<PortProvider[]>(r ?? [])),
  agentPortImportPreview: (args: { provider: string }): Promise<ImportPreview> =>
    unwrap(AgentPortService.ImportPreview(args)).then((r) => trust<ImportPreview>(r)),
  agentPortImportApply: (args: ImportApplyArgs): Promise<PortResult> =>
    unwrap(AgentPortService.ImportApply(args)).then((r) => trust<PortResult>(r)),
  agentPortExportPreview: (args: { provider: string }): Promise<ExportPreview> =>
    unwrap(AgentPortService.ExportPreview(args)).then((r) => trust<ExportPreview>(r)),
  agentPortExportApply: (args: ExportApplyArgs): Promise<PortResult> =>
    unwrap(AgentPortService.ExportApply(args)).then((r) => trust<PortResult>(r)),
  agentPortBackups: (args: { provider: string }): Promise<Backup[]> =>
    unwrap(AgentPortService.Backups(args)).then((r) => trust<Backup[]>(r ?? [])),
  agentPortRestore: (args: RestoreArgs): Promise<PortResult> =>
    unwrap(AgentPortService.Restore(args)).then((r) => trust<PortResult>(r)),
  agentPortCancel: (args: { token: string }): Promise<void> =>
    unwrap(AgentPortService.Cancel(args)).then(() => undefined),
  onAgentSettingsChanged: (cb: () => void): (() => void) => on(CHANNEL.agentSettingsChanged, cb),
  adeTaskWorkflows: (): Promise<V2.WorkflowsResult> =>
    unwrap(AdeTaskService.Workflows()).then((r) => trust<V2.WorkflowsResult>(r)),
  adeTaskRepos: (): Promise<V2.ReposResult> =>
    unwrap(AdeTaskService.Repos()).then((r) => trust<V2.ReposResult>(r)),
  adeTaskWorkflowYaml: (args: V2.FileNameArgs): Promise<V2.WorkflowYaml> =>
    unwrap(AdeTaskService.WorkflowYaml(args)).then((r) => trust<V2.WorkflowYaml>(r)),
  adeTaskValidateWorkflowYaml: (
    args: V2.ValidateWorkflowYamlArgs,
  ): Promise<V2.WorkflowValidation> =>
    unwrap(AdeTaskService.ValidateWorkflowYaml(args)).then((r) => trust<V2.WorkflowValidation>(r)),
  adeTaskSaveWorkflow: (args: V2.SaveWorkflowArgs): Promise<V2.WorkflowEntry> =>
    unwrap(AdeTaskService.SaveWorkflow(args)).then((r) => trust<V2.WorkflowEntry>(r)),
  adeTaskSaveWorkflowYaml: (args: V2.SaveWorkflowYamlArgs): Promise<V2.WorkflowEntry> =>
    unwrap(AdeTaskService.SaveWorkflowYaml(args)).then((r) => trust<V2.WorkflowEntry>(r)),
  adeTaskPlaybookText: (args: V2.FileNameArgs): Promise<V2.PlaybookText> =>
    unwrap(AdeTaskService.PlaybookText(args)).then((r) => trust<V2.PlaybookText>(r)),
  adeTaskSavePlaybook: (args: V2.SavePlaybookArgs): Promise<V2.PlaybookEntry> =>
    unwrap(AdeTaskService.SavePlaybook(args)).then((r) => trust<V2.PlaybookEntry>(r)),
  adeTaskImportPlaybook: (args: V2.ImportPlaybookArgs): Promise<V2.PlaybookEntry> =>
    unwrap(AdeTaskService.ImportPlaybook(args)).then((r) => trust<V2.PlaybookEntry>(r)),
  adeTaskNewPlaybook: (args: V2.NewPlaybookArgs): Promise<V2.PlaybookEntry> =>
    unwrap(AdeTaskService.NewPlaybook(args)).then((r) => trust<V2.PlaybookEntry>(r)),
  adeTaskStepYaml: (args: V2.FileNameArgs): Promise<V2.StepYaml> =>
    unwrap(AdeTaskService.StepYaml(args)).then((r) => trust<V2.StepYaml>(r)),
  adeTaskValidateStepYaml: (args: V2.ValidateStepYamlArgs): Promise<V2.StepValidation> =>
    unwrap(AdeTaskService.ValidateStepYaml(args)).then((r) => trust<V2.StepValidation>(r)),
  adeTaskSaveStep: (args: V2.SaveStepArgs): Promise<V2.StepEntry> =>
    unwrap(AdeTaskService.SaveStep(args)).then((r) => trust<V2.StepEntry>(r)),
  adeTaskSaveStepYaml: (args: V2.SaveStepYamlArgs): Promise<V2.StepEntry> =>
    unwrap(AdeTaskService.SaveStepYaml(args)).then((r) => trust<V2.StepEntry>(r)),
  adeTaskNewStep: (args: V2.NewStepArgs): Promise<V2.StepEntry> =>
    unwrap(AdeTaskService.NewStep(args)).then((r) => trust<V2.StepEntry>(r)),
  adeTaskDeleteStep: (args: V2.DeleteStepArgs): Promise<void> =>
    unwrap(AdeTaskService.DeleteStep(args)),
  adeTaskAddFolder: (args: V2.FolderArgs): Promise<V2.FolderImportResult> =>
    unwrap(AdeTaskService.AddFolder(args)).then((r) => trust<V2.FolderImportResult>(r)),
  adeTaskSetFolderWatch: (args: V2.FolderArgs): Promise<V2.Folder> =>
    unwrap(AdeTaskService.SetFolderWatch(args)).then((r) => trust<V2.Folder>(r)),
  adeTaskSetFolderHidden: (args: V2.FolderHiddenArgs): Promise<V2.Folder> =>
    unwrap(AdeTaskService.SetFolderHidden(args)).then((r) => trust<V2.Folder>(r)),
  adeTaskRemoveFolder: (args: V2.PathArgs): Promise<void> =>
    unwrap(AdeTaskService.RemoveFolder(args)),
  adeTaskRecordMerge: (args: V2.RecordMergeArgs): Promise<void> =>
    unwrap(AdeTaskService.RecordMerge(args)),
  adeTaskBeginMerge: (args: V2.BeginMergeArgs): Promise<void> =>
    unwrap(AdeTaskService.BeginMerge(args)),
  adeTaskEndMerge: (args: V2.BranchArgs): Promise<void> => unwrap(AdeTaskService.EndMerge(args)),
  adeTaskStartRun: (args: V2.StartRunArgs): Promise<V2.StartRunResult> =>
    unwrap(AdeTaskService.StartRun(args)).then((r) => trust<V2.StartRunResult>(r)),
  adeTaskSetTaskWorkflow: (args: V2.SetTaskWorkflowArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.SetTaskWorkflow(args)).then((r) => trust<V2.Task>(r)),
  adeTaskApprove: (args: V2.StepArgs): Promise<void> => unwrap(AdeTaskService.Approve(args)),
  adeTaskRetryRun: (args: V2.RunArgs): Promise<void> => unwrap(AdeTaskService.RetryRun(args)),
  adeTaskResumeRun: (args: V2.RunArgs): Promise<void> => unwrap(AdeTaskService.ResumeRun(args)),
  adeTaskStepDone: (args: V2.StepDoneArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.StepDone(args)).then((r) => trust<V2.Task>(r)),
  adeTaskHandovers: (args: V2.TaskArgs): Promise<V2.HandoversResult> =>
    unwrap(AdeTaskService.Handovers(args)).then((r) => trust<V2.HandoversResult>(r)),
  adeTaskTimeline: (args: V2.TaskArgs): Promise<V2.TaskTimeline> =>
    unwrap(AdeTaskService.Timeline(args)).then((r) => trust<V2.TaskTimeline>(r)),
  adeTaskAddNote: (args: V2.AddNoteArgs): Promise<V2.Handover> =>
    unwrap(AdeTaskService.AddNote(args)).then((r) => trust<V2.Handover>(r)),
  adeTaskProofs: (args: V2.TaskArgs): Promise<V2.TaskProofsResult> =>
    unwrap(AdeTaskService.TaskProofs(args)).then((r) => trust<V2.TaskProofsResult>(r)),
  adeTaskDbAudit: (args: V2.DbAuditArgs): Promise<V2.DbAuditResult> =>
    unwrap(AdeTaskService.DbAudit(args)).then((r) => trust<V2.DbAuditResult>(r)),
  adeTaskUpdateHandover: (args: V2.UpdateHandoverArgs): Promise<void> =>
    unwrap(AdeTaskService.UpdateHandover(args)),
  adeTaskDismissHandover: (args: V2.TaskArgs): Promise<void> =>
    unwrap(AdeTaskService.DismissHandover(args)),
  adeTaskArtifacts: (args: V2.TaskArgs): Promise<V2.ArtifactsResult> =>
    unwrap(AdeTaskService.Artifacts(args)).then((r) => trust<V2.ArtifactsResult>(r)),
  adeTaskTrackedUpdates: (): Promise<V2.TrackedUpdatesResult> =>
    unwrap(AdeTaskService.TrackedUpdates()).then((r) => trust<V2.TrackedUpdatesResult>(r)),
  adeTaskMarkTrackedSeen: (args: V2.MarkTrackedSeenArgs): Promise<void> =>
    unwrap(AdeTaskService.MarkTrackedSeen(args)),
  onAdeTaskUpdates: (cb: () => void): (() => void) => on(CHANNEL.adeTaskUpdates, cb),
  cliTools: (refresh: boolean): Promise<CliToolsResult> =>
    unwrap(GitHostService.Tools({ refresh })).then((r) => trust<CliToolsResult>(r)),
  adeTaskAddLink: (args: V2.AddLinkArgs): Promise<V2.LinkResult> =>
    unwrap(AdeTaskService.AddLink(args)).then((r) => trust<V2.LinkResult>(r)),
  adeTaskEditLink: (args: V2.EditLinkArgs): Promise<V2.LinkResult> =>
    unwrap(AdeTaskService.EditLink(args)).then((r) => trust<V2.LinkResult>(r)),
  adeTaskRemoveArtifact: (args: V2.RemoveArtifactArgs): Promise<void> =>
    unwrap(AdeTaskService.RemoveArtifact(args)),
  adeTaskDismissFoundLink: (args: V2.DismissFoundLinkArgs): Promise<void> =>
    unwrap(AdeTaskService.DismissFoundLink(args)),
  adeTaskDetailsDiskChanges: (args: V2.DiskChangesArgs): Promise<V2.DiskChange[]> =>
    unwrap(AdeTaskService.DetailsDiskChanges(args)).then((r) => trust<V2.DiskChange[]>(r ?? [])),
  adeTaskDetailsAcceptDisk: (args: V2.DiskResolveArgs): Promise<void> =>
    unwrap(AdeTaskService.DetailsAcceptDisk(args)),
  adeTaskDetailsDiscardDisk: (args: V2.DiskResolveArgs): Promise<void> =>
    unwrap(AdeTaskService.DetailsDiscardDisk(args)),
  adeTaskDetailsFolder: (args: V2.DiskChangesArgs): Promise<V2.DetailsFolder> =>
    unwrap(AdeTaskService.DetailsFolder(args)).then((r) => trust<V2.DetailsFolder>(r)),
  adeTaskSetTaskStep: (args: V2.SetTaskStepArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.SetTaskStep(args)).then((r) => trust<V2.Task>(r)),
  adeTaskNextPass: (args: V2.NextPassArgs): Promise<V2.NextPassResult> =>
    unwrap(AdeTaskService.NextPass(args)).then((r) => trust<V2.NextPassResult>(r)),
  adeTaskSaveStatuses: (args: V2.SaveStatusesArgs): Promise<V2.SaveStatusesResult> =>
    unwrap(AdeTaskService.SaveStatuses(args)).then((r) => trust<V2.SaveStatusesResult>(r)),
  adeTaskRetrySetup: (args: V2.BranchArgs): Promise<void> =>
    unwrap(AdeTaskService.RetrySetup(args)),
  adeTaskReadLog: (args: V2.ReadLogArgs): Promise<V2.LogPage> =>
    unwrap(AdeTaskService.ReadLog(args)).then((r) => trust<V2.LogPage>(r)),
  adeTaskRunSandbox: (args: V2.RunArgs): Promise<V2.RunSandboxDetail> =>
    unwrap(AdeTaskService.RunSandbox(args)).then((r) => trust<V2.RunSandboxDetail>(r)),
  adeTaskSessionSandbox: (args: V2.SessionSandboxArgs): Promise<V2.RunSandboxDetail> =>
    unwrap(AdeTaskService.SessionSandbox(args)).then((r) => trust<V2.RunSandboxDetail>(r)),
  adeTaskSessions: (): Promise<V2.SessionsResult> =>
    unwrap(AdeTaskService.Sessions()).then((r) => trust<V2.SessionsResult>(r)),
  adeTaskMarkSessionSeen: (args: V2.MarkSessionSeenArgs): Promise<boolean> =>
    unwrap(AdeTaskService.MarkSessionSeen(args)).then((r) => trust<boolean>(r)),
  adeTaskStopRun: (args: V2.RunArgs): Promise<void> => unwrap(AdeTaskService.StopRun(args)),
  adeTaskReviewStep: (args: V2.BranchArgs): Promise<V2.ReviewStepState> =>
    unwrap(AdeTaskService.ReviewStep(args)).then((r) => trust<V2.ReviewStepState>(r)),
  adeTaskSendReview: (args: V2.SendReviewArgs): Promise<void> =>
    unwrap(AdeTaskService.SendReview(args)),
  adeTaskFinishReview: (args: V2.FinishReviewArgs): Promise<void> =>
    unwrap(AdeTaskService.FinishReview(args)),
  adeTaskTakeOver: (args: V2.TakeOverArgs): Promise<V2.Launch> =>
    unwrap(AdeTaskService.TakeOver(args)).then((r) => trust<V2.Launch>(r)),
  adeTaskRestartSession: (args: V2.RestartSessionArgs): Promise<V2.Launch> =>
    unwrap(AdeTaskService.RestartSession(args)).then((r) => trust<V2.Launch>(r)),
  adeTaskCloseSession: (args: V2.CloseSessionArgs): Promise<void> =>
    unwrap(AdeTaskService.CloseSession(args)),
  adeTaskLaunchStep: (args: V2.LaunchStepArgs): Promise<V2.Launch> =>
    unwrap(AdeTaskService.LaunchStep(args)).then((r) => trust<V2.Launch>(r)),
  adeTaskStartBranch: (args: V2.StartBranchArgs): Promise<V2.Launch> =>
    unwrap(AdeTaskService.StartBranch(args)).then((r) => trust<V2.Launch>(r)),
  adeTaskStartAdHoc: (args: V2.StartAdHocArgs): Promise<V2.Launch> =>
    unwrap(AdeTaskService.StartAdHoc(args)).then((r) => trust<V2.Launch>(r)),
  adeTaskRebasePreview: (args: V2.OntoArgs): Promise<V2.RebasePreview> =>
    unwrap(AdeTaskService.RebasePreview(args)).then((r) => trust<V2.RebasePreview>(r)),
  adeTaskRebase: (args: V2.RebaseArgs): Promise<V2.RebaseStart> =>
    unwrap(AdeTaskService.Rebase(args)).then((r) => trust<V2.RebaseStart>(r)),
  adeTaskAskOrchestrator: (args: V2.AskArgs): Promise<V2.AskResult> =>
    unwrap(AdeTaskService.AskOrchestrator(args)).then((r) => trust<V2.AskResult>(r)),
  adeTaskAbortRebase: (args: V2.BranchArgs): Promise<void> =>
    unwrap(AdeTaskService.AbortRebase(args)),
  adeTaskSetBranchBase: (args: V2.SetBranchBaseArgs): Promise<void> =>
    unwrap(AdeTaskService.SetBranchBase(args)),
  adeTaskRepoBranches: (args: V2.RepoBranchesArgs): Promise<V2.RepoBranches> =>
    unwrap(AdeTaskService.RepoBranches(args)).then((r) => trust<V2.RepoBranches>(r)),
  adeTaskSend: (args: V2.SendArgs): Promise<void> => unwrap(AdeTaskService.Send(args)),
  adeTaskFocusSession: (args: V2.FocusSessionArgs): Promise<boolean> =>
    unwrap(AdeTaskService.FocusSession(args)),
  adeTaskOpenReviewWindow: (args: V2.BranchArgs): Promise<boolean> =>
    unwrap(AdeTaskService.OpenReviewWindow(args)),
  adeTaskReviewWindowTarget: (args: V2.WindowKeyArgs): Promise<V2.ReviewWindowTarget | null> =>
    unwrap(AdeTaskService.ReviewWindowTarget(args)).then((r) =>
      trust<V2.ReviewWindowTarget | null>(r),
    ),
  adeTaskOpenFilesWindow: (args: V2.TaskArgs): Promise<boolean> =>
    unwrap(AdeTaskService.OpenFilesWindow(args)),
  adeTaskFilesWindowTarget: (args: V2.WindowKeyArgs): Promise<V2.TaskFilesWindowTarget | null> =>
    unwrap(AdeTaskService.FilesWindowTarget(args)).then((r) =>
      trust<V2.TaskFilesWindowTarget | null>(r),
    ),
  // Read-only file view of a task branch's worktree: only a branch id and a relative path cross the
  // boundary.
  adeTaskFiles: (args: V2.TaskFilesDirArgs): Promise<V2.TaskFileDir> =>
    unwrap<Awaited<ReturnType<typeof AdeTaskService.TaskFiles>>>(
      AdeTaskService.TaskFiles(args),
    ).then((r) =>
      trust<V2.TaskFileDir>({
        ...r,
        entries: r.entries ?? [],
        root: r.root ?? '',
        main: r.main ?? false,
      }),
    ),
  adeTaskFilesStatus: (args: V2.BranchArgs): Promise<V2.TaskFileStatus> =>
    unwrap<Awaited<ReturnType<typeof AdeTaskService.TaskFilesStatus>>>(
      AdeTaskService.TaskFilesStatus(args),
    ).then((r) => trust<V2.TaskFileStatus>(r.status ?? {})),
  adeTaskFilesFind: (branchId: string, query: string): Promise<V2.TaskFoundPaths> =>
    unwrap<Awaited<ReturnType<typeof AdeTaskService.TaskFilesFind>>>(
      AdeTaskService.TaskFilesFind({ branchId, query }),
    ).then((r) => trust<V2.TaskFoundPaths>({ ...r, paths: r.paths ?? [] })),
  adeTaskFileRead: (branchId: string, path: string, ifStat?: FileStat): Promise<FileRead> =>
    unwrap(AdeTaskService.TaskFileRead({ branchId, path, ifStat })).then((r) => trust<FileRead>(r)),
  adeTaskFileWrite: (
    branchId: string,
    path: string,
    text: string,
    baseHash: string,
  ): Promise<WriteFileResult> =>
    unwrap(AdeTaskService.TaskFileWrite({ branchId, path, text, baseHash })).then((r) =>
      trust<WriteFileResult>(r),
    ),
  // One 1-based line; the all-zero sha marks an uncommitted line. Not cancellable: the bound
  // promise has no abort.
  adeTaskFileBlame: (
    branchId: string,
    path: string,
    line: number,
  ): Promise<ResultOf<'blame.line'>> =>
    unwrap(AdeTaskService.TaskFileBlame({ branchId, path, line })).then((r) =>
      trust<ResultOf<'blame.line'>>(r),
    ),
  // Results stream on onCodeSearch, matched by searchId.
  adeTaskFilesSearch: (branchId: string, req: SearchRequest): Promise<{ searchId: string }> =>
    unwrap(AdeTaskService.TaskFilesSearch({ branchId, windowKey, ...req })).then((r) =>
      trust<{ searchId: string }>(r),
    ),
  adeTaskFilesCancelSearch: (branchId: string): Promise<void> =>
    unwrap(AdeTaskService.TaskFilesCancelSearch({ branchId })),
  adeTaskFilesClose: (branchId: string): Promise<void> =>
    unwrap(AdeTaskService.TaskFilesClose({ branchId })),
  adeTaskFileReveal: (branchId: string, path: string): Promise<void> =>
    unwrap(AdeTaskService.TaskFileReveal({ branchId, path })),
  adeTaskFileOpenInEditor: (branchId: string, path: string): Promise<void> =>
    unwrap(AdeTaskService.TaskFileOpenInEditor({ branchId, path })),
  adeTaskFilesLaunchers: (): Promise<V2.TaskFilesLaunchers> =>
    unwrap(AdeTaskService.TaskFilesLaunchers()).then((r) => trust<V2.TaskFilesLaunchers>(r)),

  adeTaskReviewWorking: (args: V2.BranchArgs): Promise<V2.ReviewWorking> =>
    unwrap(AdeTaskService.ReviewWorking(args)).then((r) => trust<V2.ReviewWorking>(r)),
  adeTaskReviewWorkingDiff: (args: V2.ReviewWorkingDiffArgs): Promise<DiffContent> =>
    unwrap(AdeTaskService.ReviewWorkingDiff(args)).then((r) => trust<DiffContent>(r)),
  adeTaskReviewWorkingFile: (args: V2.ReviewWorkingDiffArgs): Promise<V2.ReviewWorkingFileReview> =>
    unwrap(AdeTaskService.ReviewWorkingFile(args)).then((r) =>
      trust<V2.ReviewWorkingFileReview>(r),
    ),
  adeTaskReviewWorkingStamp: (args: V2.ReviewWorkingStampArgs): Promise<V2.ReviewWorkingStamp> =>
    unwrap(AdeTaskService.ReviewWorkingStamp(args)).then((r) => trust<V2.ReviewWorkingStamp>(r)),
  adeTaskReviewSync: (args: V2.BranchArgs): Promise<V2.ReviewSync> =>
    unwrap(AdeTaskService.ReviewSync(args)).then((r) => trust<V2.ReviewSync>(r)),
  adeTaskReviewFetch: (args: V2.BranchArgs): Promise<V2.ReviewFetchResult> =>
    unwrap(AdeTaskService.ReviewFetch(args)).then((r) => trust<V2.ReviewFetchResult>(r)),
  adeTaskReviewUpdateLocal: (args: V2.ReviewUpdateLocalArgs): Promise<V2.ReviewSync> =>
    unwrap(AdeTaskService.ReviewUpdateLocal(args)).then((r) => trust<V2.ReviewSync>(r)),
  adeTaskReviewWorkingMark: (args: V2.ReviewWorkingMarkArgs): Promise<V2.ReviewWorkingMarkResult> =>
    unwrap(AdeTaskService.ReviewWorkingMark(args)).then((r) =>
      trust<V2.ReviewWorkingMarkResult>(r),
    ),
  adeTaskReviewWorkingComments: (args: V2.BranchArgs): Promise<V2.ReviewWorkingCommentsResult> =>
    unwrap(AdeTaskService.ReviewWorkingComments(args)).then((r) =>
      trust<V2.ReviewWorkingCommentsResult>(r),
    ),
  adeTaskReviewWorkingCommentAdd: (args: V2.ReviewWorkingCommentAddArgs): Promise<ReviewComment> =>
    unwrap(AdeTaskService.ReviewWorkingCommentAdd(args)).then((r) => trust<ReviewComment>(r)),
  adeTaskReviewAgent: (args: V2.TaskArgs): Promise<V2.ReviewAgentState> =>
    unwrap(AdeTaskService.ReviewAgent(args)).then((r) => trust<V2.ReviewAgentState>(r)),
  adeTaskLaunchReviewAgent: (args: V2.TaskArgs): Promise<V2.ReviewAgentLaunch> =>
    unwrap(AdeTaskService.LaunchReviewAgent(args)).then((r) => trust<V2.ReviewAgentLaunch>(r)),
  adeTaskForwardReviewComments: (args: V2.BranchArgs): Promise<V2.ForwardReviewResult> =>
    unwrap(AdeTaskService.ForwardReviewComments(args)).then((r) =>
      trust<V2.ForwardReviewResult>(r),
    ),
  adeTaskPanelForward: (args: V2.TaskArgs): Promise<V2.PanelForward> =>
    unwrap(AdeTaskService.PanelForward(args)).then((r) => trust<V2.PanelForward>(r)),
  adeTaskForwardPanelEdits: (args: V2.TaskArgs): Promise<V2.PanelForwardResult> =>
    unwrap(AdeTaskService.ForwardPanelEdits(args)).then((r) => trust<V2.PanelForwardResult>(r)),
  adeTaskDismissPanelEdits: (args: V2.TaskArgs): Promise<void> =>
    unwrap(AdeTaskService.DismissPanelEdits(args)),
  adeTaskReviewForwardText: (args: V2.BranchArgs): Promise<V2.ReviewForwardText> =>
    unwrap(AdeTaskService.ReviewForwardText(args)).then((r) => trust<V2.ReviewForwardText>(r)),
  adeTaskArchiveRisk: (args: V2.TaskArgs): Promise<V2.ArchiveRisk> =>
    unwrap(AdeTaskService.ArchiveRisk(args)).then((r) => trust<V2.ArchiveRisk>(r)),
  adeTaskRequiredServices: (args: V2.TaskArgs): Promise<V2.RequiredServices> =>
    unwrap(AdeTaskService.RequiredServices(args)).then((r) => trust<V2.RequiredServices>(r)),
  adeTaskArchiveTask: (args: V2.ArchiveTaskArgs): Promise<void> =>
    unwrap(AdeTaskService.ArchiveTask(args)),
  adeTaskArchivedTask: (args: V2.TaskArgs): Promise<V2.ArchivedTask> =>
    unwrap(AdeTaskService.ArchivedTask(args)).then((r) => trust<V2.ArchivedTask>(r)),
  adeTaskRestoreTask: (args: V2.TaskArgs): Promise<V2.Task> =>
    unwrap(AdeTaskService.RestoreTask(args)).then((r) => trust<V2.Task>(r)),
  onAdeTaskBoard: (cb: (change: BoardChange) => void): (() => void) =>
    on(CHANNEL.adeTaskBoard, (event: V2.BoardChangedEvent | null) =>
      cb(normalizeBoardEvent(event)),
    ),
  onAdeTaskWorkflows: (cb: () => void): (() => void) => on(CHANNEL.adeTaskWorkflows, cb),
  onAdeTaskRepos: (cb: () => void): (() => void) => on(CHANNEL.adeTaskRepos, cb),
  onAdeTaskRuns: (cb: (event: V2.RunsChangedEvent) => void): (() => void) =>
    on(CHANNEL.adeTaskRuns, cb),
  onAdeTaskLog: (cb: (event: V2.LogEvent) => void): (() => void) => on(CHANNEL.adeTaskLog, cb),
  onAdeTaskSessions: (cb: () => void): (() => void) => on(CHANNEL.adeTaskSessions, cb),
  onAdeTaskReview: (cb: (event: V2.ReviewEvent) => void): (() => void) =>
    on(CHANNEL.adeTaskReview, cb),
  onAdeTaskDbAudit: (cb: (event: V2.DbAuditEvent) => void): (() => void) =>
    on(CHANNEL.adeTaskDbAudit, cb),
  onAdeTaskOpenSession: (cb: (event: V2.OpenSessionEvent) => void): (() => void) =>
    on(CHANNEL.adeTaskOpenSession, cb),

  // The window reports what it shows; a notification click pushes reveal events back to the owning
  // window.
  agentNotifyReportFocus: (args: Omit<AgentNotifyFocus, 'windowKey'>): Promise<void> =>
    unwrap(AgentNotifyService.ReportFocus({ windowKey, ...args })),
  agentNotifySendTest: (): Promise<void> => unwrap(AgentNotifyService.SendTest()),
  onAgentRevealTerminal: (cb: (event: { terminalId: string }) => void): (() => void) =>
    on('kira:agent:revealTerminal', cb),
  onAgentRevealTask: (cb: (event: { taskId: string }) => void): (() => void) =>
    on('kira:agent:revealTask', cb),
  onAgentRevealScriptRun: (cb: (event: { runId: string; label: string }) => void): (() => void) =>
    on('kira:agent:revealScriptRun', cb),
  // Claude Code usage limits for the ADE status bar.
  agentUsageGet: (): Promise<AgentUsageSnapshot> => unwrap(AgentUsageService.Get()),
  onAgentUsage: (cb: (snapshot: AgentUsageSnapshot) => void): (() => void) =>
    on('kira:agent:usage', cb),
};

export interface AgentUsageWindow {
  usedPercent: number;
  /** Unix milliseconds. */
  resetsAt: number;
}

export interface AgentUsageSnapshot {
  /** ok, waiting or off. */
  state: string;
  /** session or run; empty until a reading arrives. */
  source: string;
  fiveHour: AgentUsageWindow | null;
  sevenDay: AgentUsageWindow | null;
  /** Unix milliseconds. */
  updatedAt: number;
}

interface AgentNotifyFocus {
  windowKey: string;
  focused: boolean;
  module: string;
  activeTerminalId: string;
  adeTaskId: string;
  activeScriptRunId: string;
}

export const control = { ...coreControl, ...spaceControl };
