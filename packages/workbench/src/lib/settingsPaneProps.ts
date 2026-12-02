import type { ComputedRef, Ref } from 'vue';

// The prop contract every settings pane takes — the shape SettingsShell.vue's `#pane` scoped slot
// hands each pane, plus `active` (the app's `workbench/SettingsDialog.vue` binds it per pane,
// `activeSection === '<Section>'`). Generic over `S`, the app's `SettingsSections`, which a
// package cannot import.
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
