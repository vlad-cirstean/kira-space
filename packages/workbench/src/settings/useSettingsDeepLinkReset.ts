import { onBeforeUnmount } from 'vue';

// SettingsDialog clears the deep-link section on unmount, so a later plain open (gear, palette)
// never inherits it.
export function useSettingsDeepLinkReset<S extends string>(store: {
  settingsSection: S | null;
}): void {
  onBeforeUnmount(() => {
    store.settingsSection = null;
  });
}
