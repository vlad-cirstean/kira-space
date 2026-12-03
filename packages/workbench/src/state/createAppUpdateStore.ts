import { useMutation, useQuery } from '@tanstack/vue-query';
import { defineStore } from 'pinia';
import { computed, type InjectionKey, ref, watch } from 'vue';
import { useMutationAction } from '../behaviour/asyncAction';
import { usePersistedState } from '../behaviour/persisted';
import { TIMING } from '../behaviour/timing';
import { errorText, toCodedError } from '../bridge/codedError';
import { fireAndForget } from '../bridge/fireAndForget';
import type { AppUpdateStatus } from '../bridge/wireTypes';
import { queryClient } from './queryClient';

// The update poll, install/cancel and the dialog's auto-open/dismiss rules. Injected into package
// components (appUpdateStoreKey), so the factory stays in the package.

export interface AppUpdateControl {
  updateStatus(): Promise<AppUpdateStatus>;
  updateCheck(): Promise<AppUpdateStatus>;
  updateInstall(): Promise<void>;
  updateCancelInstall(): Promise<void>;
  promptsRaiseUpdate(ref: string): Promise<void>;
  promptsDismiss(id: string): Promise<void>;
}

// Pull, not push: Go decides cadence; the hourly poll is a ceiling under UpdateService.Status's
// cache floor.

export function createAppUpdateStore(control: AppUpdateControl, appName: string) {
  return defineStore('appUpdate', () => {
    // Off until initAppUpdate() flips it after app.mount: an eager query would fetch before then.
    const enabled = ref(false);

    const statusQuery = useQuery(
      {
        queryKey: ['appUpdate'],
        queryFn: control.updateStatus,
        refetchInterval: TIMING.pollHourly,
        // Kept: the old setInterval poll ignored window focus.
        refetchIntervalInBackground: true,
        staleTime: 0,
        enabled,
      },
      queryClient,
    );

    // A failed poll keeps the previous data and renders nothing: an error never clears `data`.
    const available = computed(() => statusQuery.data.value?.updateAvailable ?? false);
    const currentVersion = computed(() => statusQuery.data.value?.currentVersion ?? '');
    const targetVersion = computed(() => statusQuery.data.value?.targetVersion ?? '');
    const newestVersion = computed(() => statusQuery.data.value?.newestVersion ?? '');
    const stepped = computed(
      () =>
        available.value &&
        newestVersion.value !== '' &&
        newestVersion.value !== targetVersion.value,
    );
    const installLogPath = computed(() => statusQuery.data.value?.installLogPath ?? '');

    // Shared by every window (same origin): VueUse syncs it via `storage`, so Later in one window
    // silences all.
    const dismissedVersion = usePersistedState('kira.appUpdate.dismissedVersion', '');

    const dialogOpen = ref(false);
    const installMutation = useMutation(
      { mutationKey: ['appUpdate', 'install'], mutationFn: control.updateInstall },
      queryClient,
    );
    const installAction = useMutationAction(installMutation, {
      describe: (err) => (toCodedError(err).code === 'E_CANCELLED' ? null : errorText(err)),
    });
    const installing = installAction.pending;
    const installError = installAction.error;

    const checkRequested = ref(false);
    const checkMutation = useMutation(
      {
        mutationKey: ['appUpdate', 'check'],
        mutationFn: control.updateCheck,
        onSuccess: (s) => queryClient.setQueryData(['appUpdate'], s),
      },
      queryClient,
    );
    const checkAction = useMutationAction(checkMutation);
    const checking = checkAction.pending;
    const checkError = checkAction.error;

    // One popup per new target, in one window; Later silences that target. Skipped while installing
    // so the dialog stays open.
    watch([available, targetVersion, dismissedVersion], ([isAvailable, target, dismissed]) => {
      if (installing.value) return;
      // The open dialog already shows the update; no second popup.
      if (isAvailable && target !== dismissed && !dialogOpen.value) {
        // Best effort: the status-bar item still opens the dialog.
        fireAndForget(control.promptsRaiseUpdate(target), 'appUpdate');
      } else if (dismissed === target) {
        dialogOpen.value = false;
      }
    });

    function initAppUpdate(): void {
      enabled.value = true;
    }

    function openUpdateDialog(): void {
      checkAction.reset();
      dialogOpen.value = true;
    }

    async function checkForUpdates(): Promise<void> {
      if (installing.value) return;
      checkRequested.value = true;
      dialogOpen.value = true;
      await checkAction.run();
    }

    function later(): void {
      if (installing.value) return;
      // A closed dialog drops its check outcome.
      checkAction.reset();
      if (!available.value) {
        dialogOpen.value = false;
        checkRequested.value = false;
        return;
      }
      dismissedVersion.value = targetVersion.value;
      dialogOpen.value = false;
      // The popup is already hidden; a stale one in another window closes with its own Later.
      fireAndForget(control.promptsDismiss(`update:${targetVersion.value}`), 'appUpdate');
    }

    async function install(): Promise<void> {
      // A successful InstallUpdate quits this process shortly after replying.
      await installAction.run();
    }

    function cancelInstall(): void {
      fireAndForget(control.updateCancelInstall(), 'appUpdate');
    }

    return {
      appName,
      available,
      currentVersion,
      targetVersion,
      newestVersion,
      stepped,
      installLogPath,
      dialogOpen,
      installing,
      installError,
      checkRequested,
      checking,
      checkError,
      initAppUpdate,
      checkForUpdates,
      openUpdateDialog,
      later,
      install,
      cancelInstall,
    };
  });
}

export type AppUpdateStore = ReturnType<ReturnType<typeof createAppUpdateStore>>;

export const appUpdateStoreKey: InjectionKey<AppUpdateStore> = Symbol('appUpdateStore');
