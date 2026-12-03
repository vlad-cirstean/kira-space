import { onBeforeUnmount } from 'vue';

// The app's SettingsDialog clears the deep-link section on unmount, so a later plain open (gear,
// palette) does not inherit it.
export function useSettingsDeepLinkReset<S extends string>(store: {
  settingsSection: S | null;
}): void {
  onBeforeUnmount(() => {
    store.settingsSection = null;
  });
}
