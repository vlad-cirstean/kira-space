import * as AgentService from '@bindings/agentservice.js';
import * as ApprovalsService from '@bindings/approvalsservice.js';
import * as FilesService from '@bindings/filesservice.js';
import * as KeepAwakeService from '@bindings/keepawakeservice.js';
import * as LayoutService from '@bindings/layoutservice.js';
import * as LifecycleService from '@bindings/lifecycleservice.js';
import * as LlmPromptsService from '@bindings/llmpromptsservice.js';
import * as PreparedService from '@bindings/preparedservice.js';
import * as PromptsService from '@bindings/promptsservice.js';
import * as SettingsService from '@bindings/settingsservice.js';
import * as TabsService from '@bindings/tabsservice.js';
import * as TerminalService from '@bindings/terminalservice.js';
import * as UpdateService from '@bindings/updateservice.js';
import * as WindowsService from '@bindings/windowsservice.js';
import * as WorkService from '@bindings/workservice.js';
import {
  type AgentEntry,
  type AgentInfo,
  agentEntrySchema,
  agentInfoSchema,
} from '@shared/domain/agent';
import {
  type ApprovalAnswerArgs,
  type ApprovalItem,
  type ApprovalResult,
  approvalItemSchema,
  approvalResultSchema,
} from '@shared/domain/approvals';
import type { Layout, LayoutPatch } from '@shared/domain/layout';
import {
  type LlmPromptChange,
  type LlmPromptList,
  type LlmPromptPreview,
  type LlmPromptPreviewArgs,
  type LlmPromptsChangedEvent,
  llmPromptListSchema,
  llmPromptPreviewSchema,
} from '@shared/domain/llmPrompts';
import type { AppMode } from '@shared/domain/mode';
import { type PreparedItem, preparedItemSchema } from '@shared/domain/prepared';
import type { QuitStatus, RoutedPrompt, WorkSummary } from '@shared/domain/prompts';
import type { TerminalLaunchKind } from '@shared/domain/tabs';
import { type AppMetricsSample, CHANNEL, type TerminalEvent } from '@shared/protocol/events';
import { on, trust, unwrap, windowKey } from '@workbench/bridge/rpc';
import type {
  AppUpdateStatus,
  KeepAwakeStatus,
  TabTerminalPayload,
  TerminalAdopt,
  TerminalHold,
} from '@workbench/bridge/wireTypes';
import type { Settings, SettingsPatch } from '../state/settingsDomain';
import type { TabRecord } from '../state/tabDomain';

// Core window, tab, terminal and prompt calls; composed into `control` by index.ts.

/** Drag-out release, in source-window client CSS px. */
interface TabDrop {
  clientX: number;
  clientY: number;
  grabX: number;
  grabY: number;
  innerWidth: number;
  innerHeight: number;
}

type TabMoveTo = { target: string } | { newWindow: true } | { drop: TabDrop };

export interface TabMoveEntry {
  tab: TabRecord;
  incognito: boolean;
  terminal?: TabTerminalPayload;
}

/** Tabs of one move, source strip order. */
export interface TabMoveArgs {
  tabs: TabMoveEntry[];
  to: TabMoveTo;
}

/** Tab in this window's inbox; one entry per move has `focus`. */
export interface TabInbound extends TabMoveEntry {
  focus: boolean;
}

export interface TabWindowTarget {
  key: string;
  number: number;
}

export interface FolderChoice {
  canceled: boolean;
  path: string | null;
}

// The generated patch spells each group `| null`; the domain patch omits.
type SettingsWirePatch = Parameters<typeof SettingsService.Set>[0]['patch'];

// The generated `Kind` enum lives outside `@bindings`; its `update` member is a string.
type RaiseKind = Parameters<typeof PromptsService.Raise>[0]['kind'];

// Async work a close waits for before it acknowledges the flush.
const flushBarriers = new Set<() => Promise<void>>();

export const coreControl = {
  settingsGetAll: (): Promise<Settings> =>
    unwrap(SettingsService.GetAll()).then((r) => trust<Settings>(r)),
  settingsSet: (patch: SettingsPatch): Promise<Settings> =>
    unwrap(SettingsService.Set({ patch: patch as SettingsWirePatch })).then((r) =>
      trust<Settings>(r),
    ),
  onSettingsChanged: (cb: (settings: Settings) => void): (() => void) =>
    on(CHANNEL.settingsChanged, cb),

  layoutGetAll: (): Promise<Layout> => unwrap(LayoutService.GetAll()).then((r) => trust<Layout>(r)),
  layoutSet: (patch: LayoutPatch): Promise<Layout> =>
    unwrap(LayoutService.Set({ patch })).then((r) => trust<Layout>(r)),
  onLayoutChanged: (cb: (layout: Layout) => void): (() => void) => on(CHANNEL.layoutChanged, cb),

  onFlushBeforeClose: (cb: () => void): (() => void) => on(CHANNEL.appFlushBeforeClose, cb),
  appFlushed: (): void => {
    void LifecycleService.Flushed({ windowKey });
  },
  onWindowFlushBeforeClose: (cb: () => void): (() => void) =>
    on(CHANNEL.windowFlushBeforeClose, cb),
  /** Runs before the flush ack, so the close waits for fn (the shell's own timeout bounds it). */
  beforeWindowFlushed: (fn: () => Promise<void>): (() => void) => {
    flushBarriers.add(fn);
    return () => flushBarriers.delete(fn);
  },
  windowFlushed: (): void => {
    const barriers = [...flushBarriers].map((fn) => Promise.resolve().then(fn));
    void Promise.allSettled(barriers).then(() => LifecycleService.WindowFlushed({ windowKey }));
  },
  // Files with unsaved edits in this page: above 0 the shell holds a close and signals it back.
  lifecycleSetUnsaved: (count: number): Promise<void> =>
    unwrap(LifecycleService.SetUnsaved({ windowKey, count })),
  lifecycleCloseDiscarding: (): Promise<void> =>
    unwrap(LifecycleService.CloseDiscarding({ windowKey })),
  onWindowCloseHeld: (cb: () => void): (() => void) => on(CHANNEL.windowCloseHeld, cb),

  filesChooseFolder: (title?: string): Promise<FolderChoice> =>
    unwrap(FilesService.ChooseFolder({ title: title ?? '' })).then((r) => trust<FolderChoice>(r)),

  // Scoped to this page's workbench (windowKey).
  tabsList: (): Promise<TabRecord[]> =>
    unwrap(TabsService.List({ windowKey })).then((r) => trust<TabRecord[]>(r ?? [])),
  tabsSave: (tabs: TabRecord[]): Promise<void> => unwrap(TabsService.Save({ windowKey, tabs })),
  tabsMove: ({ tabs, to }: TabMoveArgs) =>
    unwrap(
      TabsService.Move({
        windowKey,
        tabs: tabs.map((e) => ({ ...e, terminal: e.terminal ?? null, focus: false })),
        target: 'target' in to ? to.target : '',
        newWindow: 'newWindow' in to,
        drop: 'drop' in to ? to.drop : null,
      }),
    ).then((r) => trust<{ windowKey: string; created: boolean }>(r)),
  tabsInbound: (): Promise<TabInbound[]> =>
    unwrap(TabsService.Inbound({ windowKey })).then((r) => trust<TabInbound[]>(r ?? [])),
  tabsTargets: (): Promise<TabWindowTarget[]> =>
    unwrap(TabsService.Targets({ windowKey })).then((r) => trust<TabWindowTarget[]>(r ?? [])),
  tabsCapabilities: (): Promise<{ dragOut: boolean }> =>
    unwrap(TabsService.Capabilities()).then((r) => trust<{ dragOut: boolean }>(r)),
  /** Closes this window when it has no tab and is not the last. */
  tabsCloseEmptyWindow: (): Promise<boolean> =>
    unwrap(TabsService.CloseEmptyWindow({ windowKey })).then((r) => trust<boolean>(r)),
  onTabsInbound: (cb: () => void): (() => void) => on(CHANNEL.tabsInbound, cb),
  onWindowsChanged: (cb: () => void): (() => void) => on(CHANNEL.windowsChanged, cb),

  terminalDefaultCwd: (): Promise<{ path: string }> =>
    unwrap(TerminalService.DefaultCwd()).then((r) => trust<{ path: string }>(r)),
  terminalOpen: (
    terminalId: string,
    cwd: string,
    cols: number,
    rows: number,
    command?: string,
    launchKind?: TerminalLaunchKind,
    scriptId?: string,
    launchToken?: string,
  ): Promise<{ shell: string }> =>
    unwrap(
      TerminalService.Open({
        terminalId,
        cwd,
        cols,
        rows,
        windowKey,
        command: command ?? '',
        launchKind: launchKind ?? 'shell',
        scriptId: scriptId ?? '',
        scriptLaunchToken: launchKind === 'agent' ? '' : (launchToken ?? ''),
        agentLaunchToken: launchKind === 'agent' ? (launchToken ?? '') : '',
      }),
    ).then((r) => trust<{ shell: string }>(r)),
  terminalWrite: (terminalId: string, data: string): Promise<void> =>
    unwrap(TerminalService.Write({ terminalId, data })),
  terminalResize: (terminalId: string, cols: number, rows: number): Promise<void> =>
    unwrap(TerminalService.Resize({ terminalId, cols, rows })),
  terminalClose: (terminalId: string): Promise<void> =>
    unwrap(TerminalService.Close({ terminalId })),
  /** Buffers a live terminal's output instead of delivering it here (tab move). */
  terminalHold: (terminalId: string): Promise<TerminalHold> =>
    unwrap(TerminalService.Hold({ terminalId })).then((r) => trust<TerminalHold>(r)),
  terminalAdopt: (terminalId: string): Promise<TerminalAdopt> =>
    unwrap(TerminalService.Adopt({ terminalId, windowKey })).then((r) => trust<TerminalAdopt>(r)),
  terminalClaim: (terminalId: string): Promise<TerminalAdopt> =>
    unwrap(TerminalService.Claim({ terminalId, windowKey })).then((r) => trust<TerminalAdopt>(r)),
  terminalRelease: (terminalId: string): Promise<void> =>
    unwrap(TerminalService.Release({ terminalId })),
  onTerminal: (cb: (event: TerminalEvent) => void): (() => void) => on(CHANNEL.terminal, cb),

  onOpenSettings: (cb: () => void): (() => void) => on(CHANNEL.openSettings, cb),
  onCheckForUpdates: (cb: () => void): (() => void) => on(CHANNEL.checkForUpdates, cb),
  onToggleProjectPanel: (cb: () => void): (() => void) => on(CHANNEL.toggleProjectPanel, cb),
  onToggleOperationsPanel: (cb: () => void): (() => void) => on(CHANNEL.toggleOperationsPanel, cb),
  onTabNext: (cb: () => void): (() => void) => on(CHANNEL.tabNext, cb),
  onTabPrev: (cb: () => void): (() => void) => on(CHANNEL.tabPrev, cb),
  onTabClose: (cb: () => void): (() => void) => on(CHANNEL.tabClose, cb),

  onAppMetrics: (cb: (sample: AppMetricsSample) => void): (() => void) =>
    on(CHANNEL.appMetrics, cb),

  windowsOpenNew: (): Promise<void> => unwrap(WindowsService.OpenNew()),

  agentInfo: (): Promise<AgentInfo> =>
    unwrap(AgentService.Info()).then((r) => agentInfoSchema.parse(r)),
  agentInfoFor: (id: string): Promise<AgentInfo> =>
    unwrap(AgentService.InfoFor(id)).then((r) => agentInfoSchema.parse(r)),
  agentList: (): Promise<AgentEntry[]> =>
    unwrap(AgentService.List()).then((r) => agentEntrySchema.array().parse(r)),

  // Persisted module mode, read at boot by hydrateMode.
  windowsEnsure: (): Promise<AppMode> =>
    unwrap(WindowsService.Ensure({ windowKey })).then((r) =>
      trust<AppMode>(trust<{ mode: string }>(r).mode),
    ),
  windowsSetMode: (mode: AppMode): Promise<void> =>
    unwrap(WindowsService.SetMode({ windowKey, mode })),

  keepAwakeStatus: (): Promise<KeepAwakeStatus> =>
    unwrap(KeepAwakeService.Status()).then((r) => trust<KeepAwakeStatus>(r)),
  keepAwakeSetManual: (enabled: boolean): Promise<KeepAwakeStatus> =>
    unwrap(KeepAwakeService.SetManual({ enabled })).then((r) => trust<KeepAwakeStatus>(r)),
  onKeepAwakeChanged: (cb: (status: KeepAwakeStatus) => void): (() => void) =>
    on(CHANNEL.keepAwake, cb),

  updateStatus: (): Promise<AppUpdateStatus> =>
    unwrap(UpdateService.Status()).then((r) => trust<AppUpdateStatus>(r)),
  updateCheck: (): Promise<AppUpdateStatus> =>
    unwrap(UpdateService.Check()).then((r) => trust<AppUpdateStatus>(r)),
  updateInstall: (): Promise<void> => unwrap(UpdateService.InstallUpdate()),
  updateCancelInstall: (): Promise<void> => unwrap(UpdateService.CancelInstall()),

  promptsList: (): Promise<RoutedPrompt[]> =>
    unwrap(PromptsService.List()).then((r) => trust<RoutedPrompt[]>(r ?? [])),
  promptsClaim: (id: string): Promise<void> => unwrap(PromptsService.Claim({ id, windowKey })),
  promptsRaiseUpdate: (ref: string): Promise<void> =>
    unwrap(PromptsService.Raise({ kind: 'update' as RaiseKind, ref })),
  promptsDismiss: (id: string): Promise<void> => unwrap(PromptsService.Dismiss({ id })),
  promptsSendTest: (): Promise<void> => unwrap(PromptsService.SendTest()),
  quitStatus: (): Promise<QuitStatus> =>
    unwrap(LifecycleService.QuitStatus()).then((r) => trust<QuitStatus>(r)),
  quitConfirm: (work: 'stop' | 'keep'): Promise<void> =>
    unwrap(LifecycleService.ConfirmQuit({ work })),
  quitCancel: (): Promise<void> => unwrap(LifecycleService.CancelQuit()),
  workLive: (host: string): Promise<WorkSummary> =>
    unwrap(WorkService.Live({ host })).then((r) => trust<WorkSummary>(r)),
  workStopAll: (host: string): Promise<void> => unwrap(WorkService.StopAll({ host })),
  workAskStopAll: (host: string): Promise<void> => unwrap(WorkService.AskStopAll({ host })),
  workDismissStopAll: (host: string): Promise<void> => unwrap(WorkService.DismissStopAll({ host })),
  onPromptsChanged: (cb: (prompts: RoutedPrompt[]) => void): (() => void) =>
    on(CHANNEL.promptsChanged, (p) => cb(trust<RoutedPrompt[]>(p ?? []))),
  onPromptsReveal: (cb: (event: { id: string }) => void): (() => void) =>
    on(CHANNEL.promptsReveal, (e) => cb(trust<{ id: string }>(e))),

  /** The text behind a prepared prompt (its `ref`), once: a second take is not found. */
  preparedTake: (id: string): Promise<PreparedItem> =>
    unwrap(PreparedService.Take({ id })).then((r) => preparedItemSchema.parse(r)),

  approvalsList: (): Promise<ApprovalItem[]> =>
    unwrap(ApprovalsService.List()).then((r) => approvalItemSchema.array().parse(r ?? [])),
  approvalsAnswer: ({ ids, approve, options }: ApprovalAnswerArgs): Promise<ApprovalResult[]> =>
    unwrap(ApprovalsService.Answer({ ids, approve, options: options ?? null })).then((r) =>
      approvalResultSchema.array().parse(r ?? []),
    ),
  onApprovalsChanged: (cb: (items: ApprovalItem[]) => void): (() => void) =>
    on(CHANNEL.approvalsChanged, (p) => cb(approvalItemSchema.array().parse(p ?? []))),

  llmPromptsList: (): Promise<LlmPromptList> =>
    unwrap(LlmPromptsService.List()).then((r) => llmPromptListSchema.parse(r)),
  llmPromptsSave: (changes: LlmPromptChange[]): Promise<LlmPromptList> =>
    unwrap(LlmPromptsService.Save({ changes })).then((r) => llmPromptListSchema.parse(r)),
  llmPromptsPreview: ({ id, text, vars }: LlmPromptPreviewArgs): Promise<LlmPromptPreview> =>
    unwrap(LlmPromptsService.Preview({ id, text, vars })).then((r) =>
      llmPromptPreviewSchema.parse(r),
    ),
  onLlmPromptsChanged: (cb: (event: LlmPromptsChangedEvent) => void): (() => void) =>
    on(CHANNEL.llmPromptsChanged, (e) => cb(trust<LlmPromptsChangedEvent>(e))),
};
