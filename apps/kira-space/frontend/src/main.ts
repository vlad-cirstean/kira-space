import { i18n, installCopyTestHook } from '@theme/i18n';
import { agentControlKey } from '@workbench/agent/agentInfo';
import { approvalsControlKey } from '@workbench/approvals/approvalsQueries';
import { bootstrapShell, provideShellServices } from '@workbench/bootstrapShell';
import { logError } from '@workbench/bridge/log';
import { windowKey } from '@workbench/lib/window';
import { queryClient } from '@workbench/state/queryClient';
import { createApp, type App as VueApp, watch } from 'vue';
import App from './App.vue';
import { installAdeSignals } from './ade/queries';
import { useAgentSessionsStore } from './ade/state';
import { filesWindowTargetKey, reviewTargetKey } from './ade/v2/queries';
import { adeReaderKey } from './ade/v2/reader';
import { installAgentArrivals } from './ade/v2/review/agentHandoff';
import { activateAdeStores } from './ade/v2/state/activate';
import { useAdeFilesWindowStore } from './ade/v2/state/adeFilesWindow';
import { installAdeOpMirror } from './ade/v2/state/adeOpMirror';
import { useAdeReviewWindowStore } from './ade/v2/state/adeReviewWindow';
import { controlAdeReader } from './bridge/adeReader';
import { control } from './bridge/control';
import { captureItemKey } from './capture/queries';
import { useCaptureWindowStore } from './capture/state';
import { configSyncWindowKey } from './configsync/queries';
import { openedFilesWindowKey } from './openedfiles/queries';
import { gitWindowReady } from './repo/git/boundGit';
import { installAgentNotifyFocus } from './state/agentNotify';
import { useAppMetricsStore } from './state/appMetrics';
import { useAppUpdateStore } from './state/appUpdate';
import { useCodeReposStore } from './state/coderepos';
import { useConfigSyncWindowStore } from './state/configSyncWindow';
import { useCustomScriptsStore } from './state/customScripts';
import { useGitCredentialStore } from './state/gitCredential';
import { useKeepAwakeStore } from './state/keepAwake';
import { useLayoutStore } from './state/layout';
import { useMobileAccessStore } from './state/mobileAccess';
import { useMobileTerminalsStore } from './state/mobileTerminals';
import { useModeStore } from './state/mode';
import { openPendingFiles } from './state/openedFiles';
import { useOpenedFilesWindowStore } from './state/openedFilesWindow';
import { useOpsStore } from './state/ops';
import { pinia } from './state/pinia';
import { ensureWorkspaceShell } from './state/repoTabs';
import { useSettingsStore } from './state/settings';
import { useTabsStore } from './state/tabs';
import { useTerminalsStore } from './state/terminals';
import { wireStores } from './state/wiring';
import { GENERAL_WORKSPACE, useWorkspaceStore } from './state/workspace';
import { hydrateStudio, startStudioSync } from './studio/boot';
import { installStudioDebugHooks } from './studio/debugHooks';
import { hydrateProofWindow } from './studio/proof/boot';
import { installTabInbox } from './workbench/tabWindowMove';
// styles.css re-exports workbench.css and adds one @source; importing both would compile base.css
// as two Tailwind roots.
import './styles.css';

const PROOF_WINDOW_PREFIX = 'proof-';

function mountApp(beforeMount?: (app: VueApp) => void): void {
  const app = createApp(App);
  app.use(i18n);
  app.provide(adeReaderKey, controlAdeReader);
  // Stores activated before mount (activateAdeStores) inject these outside any component.
  app.provide(agentControlKey, control);
  app.provide(approvalsControlKey, control);
  app.use(pinia);
  provideShellServices(app, queryClient);
  beforeMount?.(app);
  app.mount('#app');
}

async function mountShell(): Promise<void> {
  wireStores();
  // Runs before app.use(pinia), so each store takes the module-level `pinia` explicitly.
  const agentSessionsStore = useAgentSessionsStore(pinia);
  const opsStore = useOpsStore(pinia);
  const appMetricsStore = useAppMetricsStore(pinia);
  const keepAwakeStore = useKeepAwakeStore(pinia);
  const layoutStore = useLayoutStore(pinia);
  const modeStore = useModeStore(pinia);
  const settingsStore = useSettingsStore(pinia);
  const codeReposStore = useCodeReposStore(pinia);
  const customScriptsStore = useCustomScriptsStore(pinia);
  const gitCredentialStore = useGitCredentialStore(pinia);
  const mobileAccessStore = useMobileAccessStore(pinia);
  const mobileTerminalsStore = useMobileTerminalsStore(pinia);
  const tabsStore = useTabsStore(pinia);
  const terminalsStore = useTerminalsStore(pinia);
  const workspaceStore = useWorkspaceStore(pinia);
  const reviewWindowStore = useAdeReviewWindowStore(pinia);
  const filesWindowStore = useAdeFilesWindowStore(pinia);
  const captureStore = useCaptureWindowStore(pinia);
  const openedFilesWindowStore = useOpenedFilesWindowStore(pinia);
  const configSyncWindowStore = useConfigSyncWindowStore(pinia);

  // A proof window boots only what it shows.
  if (windowKey.startsWith(PROOF_WINDOW_PREFIX)) {
    await control.windowsEnsure();
    await hydrateProofWindow();
    mountApp();
    return;
  }

  // Before mount(), so no push (`kira:adetask:*`, agent `Stop`) is missed. No teardown: the window
  // is the lifetime.
  installAdeSignals(queryClient, agentSessionsStore);

  // Once per page load, ahead of the first git call.
  gitWindowReady().catch((err: unknown) => logError('git', 'window reset failed', err));

  appMetricsStore.initAppMetrics();
  startStudioSync();

  // Hydrated first: the repo fall-forward below must honour a persisted `terminal`/`ade` mode.
  const [mode, filesWindow] = await Promise.all([
    control.windowsEnsure(),
    queryClient.query({
      queryKey: openedFilesWindowKey(windowKey),
      queryFn: () => control.openedFilesIsFilesWindow({ windowKey }),
    }),
  ]);
  modeStore.hydrateMode(mode);
  configSyncWindowStore.active = await queryClient.query({
    queryKey: configSyncWindowKey(windowKey),
    queryFn: () => control.configSyncIsReviewWindow({ windowKey }),
  });
  // Before hydrateTabs, so restored tabs partition under the files window's key.
  openedFilesWindowStore.active = filesWindow;

  await Promise.all([
    layoutStore.hydrateLayout(),
    settingsStore.hydrateSettings(),
    codeReposStore.initCodeRepos(),
    tabsStore.hydrateTabs(),
    hydrateStudio(),
  ]);

  // A stuck or erroring power-assertion call must never block boot.

  // Off the critical path; allSettled so one DB error never takes down the window.
  const optional = await Promise.allSettled([
    gitCredentialStore.hydrateRelayPrompts(),
    mobileAccessStore.hydrateMobileAccess(),
    mobileTerminalsStore.hydrateMobileTerminals(),
    terminalsStore.hydrateTerminalDefaults(),
    customScriptsStore.hydrateCustomScripts(),
    keepAwakeStore.initKeepAwake(),
    // A stuck or erroring subscribe must never block the rest.
    agentSessionsStore.initAgentSessions(),
    opsStore.hydrateOps(),
  ]);
  for (const result of optional) {
    if (result.status === 'rejected') {
      logError('bootstrap', 'optional store hydrate failed', result.reason);
    }
  }

  installAdeOpMirror();

  // Capture popup only; other windows get null.
  const captureItem = await queryClient.query({
    queryKey: captureItemKey(windowKey),
    queryFn: () => control.captureWindowItem({ windowKey }),
  });
  if (captureItem) captureStore.item = captureItem;

  // Review window only; other windows get null.
  const reviewTarget = await queryClient.query({
    queryKey: reviewTargetKey(windowKey),
    queryFn: () => control.adeTaskReviewWindowTarget({ windowKey }),
  });
  if (reviewTarget) {
    reviewWindowStore.target = reviewTarget;
    workspaceStore.openReviewWorkspace(reviewTarget.codeRepoId);
  }

  // Task Files window only; other windows get null.
  const taskFilesTarget = await queryClient.query({
    queryKey: filesWindowTargetKey(windowKey),
    queryFn: () => control.adeTaskFilesWindowTarget({ windowKey }),
  });
  if (taskFilesTarget) {
    filesWindowStore.taskId = taskFilesTarget.taskId;
    filesWindowStore.branchId = taskFilesTarget.branchId;
    filesWindowStore.pendingOpen = taskFilesTarget.open ?? null;
  }

  // ensureWorkspaceShell runs per restored repo after hydrateTabs, which never calls back into it.
  const workbenchWindow = !reviewTarget && !captureItem && !filesWindow && !taskFilesTarget;
  if (workbenchWindow) for (const repoId of workspaceStore.openRepos) ensureWorkspaceShell(repoId);
  // Falls forward onto the last active repo, else the first, so a relaunch skips the empty GitStart
  // screen.
  if (
    workbenchWindow &&
    workspaceStore.active === GENERAL_WORKSPACE &&
    workspaceStore.openRepos.length > 0
  ) {
    const last = workspaceStore.lastRepoKey;
    workspaceStore.activateWorkspace(
      last !== null && workspaceStore.openRepos.includes(last)
        ? last
        : (workspaceStore.openRepos[0] as string),
    );
  }

  // After restore and fall-forward, so the arrival wins.
  if (workbenchWindow) installTabInbox();
  // The orchestrator's terminal moves between a workbench window and the review window.
  if (workbenchWindow || reviewTarget) installAgentArrivals();

  // Subscribe first so no arrival is missed; no teardown, the window is the lifetime. Go drains
  // pending atomically.
  if (filesWindow) {
    control.onOpenedFilesArrived(() => void openPendingFiles());
    await openPendingFiles();
  }

  // Sync flush: ADE stores exist before AdeShell's setup on a mode switch; immediate covers a
  // window restored into ade.
  mountApp(
    workbenchWindow
      ? (app) =>
          watch(
            () => modeStore.active === 'ade',
            (on) => on && activateAdeStores(app),
            { immediate: true, flush: 'sync' },
          )
      : undefined,
  );
  // Review windows show no agent sessions.
  if (workbenchWindow) installAgentNotifyFocus();
  // An update check gains nothing from blocking first paint.
  useAppUpdateStore().initAppUpdate();
}

// Test builds only: copy-coverage specs use the pseudo-locale; probes hang off window.__kira*.
if (__KIRA_DEBUG_HOOKS__) {
  installCopyTestHook();
  installStudioDebugHooks();
}

void bootstrapShell(mountShell, 'Kira Space');
