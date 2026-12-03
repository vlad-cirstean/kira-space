import type { ComputedRef, Ref } from 'vue';

// Prop contract of every settings pane: SettingsShell's `#pane` slot shape plus `active`, generic
// since a package cannot import the app's `SettingsSections`.
export interface SettingsPaneProps<S extends Record<string, Record<string, unknown>>> {
  active: boolean;
  draft: S;
  isAtDefault: <Section extends keyof S, Key extends keyof S[Section]>(
    s: Section,
    k: Key,
  ) => boolean;
  resetLeaf: <Section extends keyof S, Key extends keyof S[Section]>(s: Section, k: Key) => void;
  registerFieldError: (id: string, error: Ref<string | null> | ComputedRef<string | null>) => void;
}
