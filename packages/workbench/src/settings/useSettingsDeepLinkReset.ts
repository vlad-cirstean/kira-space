import { onBeforeUnmount } from 'vue';

// The app's workbench/SettingsDialog.vue clears the store's deep-link section on
// unmount: a later plain open (the gear icon, the command palette)
// must not inherit a deep link this instance was opened with.
export function useSettingsDeepLinkReset<S extends string>(store: {
  settingsSection: S | null;
}): void {
  onBeforeUnmount(() => {
    store.settingsSection = null;
  });
}
