import type { AutomationsModuleContext } from '@workbench/automations/module';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { startLaunchSession } from '@workbench/terminal/startLaunch';
import { control } from '../bridge/control';
import { useCustomScriptsStore } from '../state/customScripts';
import { useLayoutStore } from '../state/layout';
import { useModeStore } from '../state/mode';
import { useSettingsStore } from '../state/settings';
import { useTabsStore } from '../state/tabs';
import { terminalFileLinks, useTerminalsStore } from '../state/terminals';
import { openTerminalTab } from '../state/terminalTabs';

// App-owned Automations context, provided once in App.vue. The 'automations' workspace reads the
// mode store directly (`visibleWorkspace`), never `repoIdOfWorkspace`/`GitPanel`.
export function createAutomationsModule(): AutomationsModuleContext {
  const customScriptsStore = useCustomScriptsStore();
  const settingsStore = useSettingsStore();
  const terminalsStore = useTerminalsStore();
  const modeStore = useModeStore();
  const tabsStore = useTabsStore();
  const layoutStore = useLayoutStore();

  return {
    chooseFolder: async (title) => (await control.filesChooseFolder(title)).path,
    defaultCwd: () => terminalsStore.terminalDefaults.cwd,
    openTerminalTab: async (opts) => {
      const { id } = openTerminalTab({
        workspaceId: 'automations',
        cwd: opts.cwd,
        launch: opts.launch,
        replace: opts.replace,
      });
      const launch = opts.launch;
      if (!launch) return;
      // Start here, not at view mount: the tab may sit unmounted in a hidden module.
      await startLaunchSession(terminalsStore, id, {
        cwd: opts.cwd,
        command: launch.command,
        launchKind: launch.kind,
        scriptId: launch.scriptId,
        launchToken: launch.launchToken,
      });
    },
    openRunTab: (state, replace) => {
      tabsStore.openTab('script-run', null, state.runId, () => state, {
        reuse: true,
        workspaceId: 'automations',
        replace,
      });
    },
    tabs: {
      list: () => tabsStore.tabsForWorkspace('automations'),
      activate: (id) => tabsStore.activateTab(id),
      patchTerminal: (id, patch) => tabsStore.patchTerminalTabState(id, patch),
    },
    host: {
      rendererDeps: {
        appearance: () => settingsStore.appearance,
        onTerminalOutput: terminalsStore.onTerminalOutput,
        writeTerminal: terminalsStore.writeTerminal,
        openLink: (url) => fireAndForget(control.openExternal(url), 'terminalLink'),
        linkActivation: 'modifier',
        fileLinks: terminalFileLinks,
      },
      terminalSession: terminalsStore.terminalSession,
      openTerminalSession: terminalsStore.openTerminalSession,
      resizeTerminal: terminalsStore.resizeTerminal,
    },
    runs: {
      list: (limit, taskId) => control.scriptRunsList(limit, taskId),
      stop: (id) => control.scriptRunsStop(id),
      resolveDir: (scriptId) => control.scriptRunsResolveDir(scriptId),
      mcpServers: () => control.scriptRunsMcpServers(),
      onChanged: (cb) => control.onScriptRunsChanged(cb),
      preview: (args) => control.scriptRunsPreview(args),
      start: (args, hash) => control.scriptRunsStart(args, hash),
      resume: (id) => control.scriptRunsResume(id),
      resumeCommand: (runId) => control.scriptRunsResumeCommand(runId),
      restoreState: () => control.scriptRunsRestoreState(),
      restore: (items) => control.scriptRunsRestore(items),
      restoreDismiss: () => control.scriptRunsRestoreDismiss(),
      readLog: (id, afterSeq) => control.scriptRunsReadLog(id, afterSeq),
      onLog: (cb) => control.onScriptRunLog(cb),
      nextFires: (cron, timezone, count) => control.scriptRunsNextFires(cron, timezone, count),
      schedulePreview: (scriptId, secrets) => control.scriptRunsSchedulePreview(scriptId, secrets),
      runScheduleNow: (scriptId, hash, secrets) =>
        control.scriptRunsRunScheduleNow(scriptId, hash, secrets),
      confirmAccept: (runId, hash, secrets) =>
        control.scriptRunsConfirmAccept(runId, hash, secrets),
      confirmDecline: (runId) => control.scriptRunsConfirmDecline(runId),
    },
    showAutomations: () => modeStore.setMode('automations'),
    showOperations: () => layoutStore.showOperationsPanel(),
    scripts: {
      records: () => customScriptsStore.records,
      collections: () => customScriptsStore.collections,
      problems: () => customScriptsStore.problems,
      secretStorage: () => customScriptsStore.secretStorage,
      create: (fields) => customScriptsStore.createCustomScript(fields),
      remove: (id) => customScriptsStore.removeCustomScript(id),
      readFile: (file) => customScriptsStore.readFile(file),
      saveFile: (file, text, baseHash) => customScriptsStore.saveFile(file, text, baseHash),
      form: (file, text, edits) => customScriptsStore.form(file, text, edits),
      setSecrets: (id, values) => customScriptsStore.setSecrets(id, values),
      setScheduleTarget: (id, taskId, branchId) =>
        customScriptsStore.setScheduleTarget(id, taskId, branchId),
      reorder: (collection, ids) => customScriptsStore.reorderScripts(collection, ids),
      reorderCollections: (names) => customScriptsStore.reorderCollections(names),
      move: (id, collection, beforeId) => customScriptsStore.move(id, collection, beforeId),
      renameCollection: (name, newName) => customScriptsStore.renameCollection(name, newName),
      removeCollection: (name) => customScriptsStore.removeCollection(name),
    },
  };
}
