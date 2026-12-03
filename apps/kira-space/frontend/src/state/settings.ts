import { ROW_HEIGHT_PX } from '@workbench/lib/rowHeight';
import { hydrateThenSubscribe } from '@workbench/state/hydrateThenSubscribe';
import { defineStore } from 'pinia';
import { reactive, ref, toRefs } from 'vue';
import { control } from '../bridge/control';
import { defaultSettings, type Settings, type SettingsPatch } from './settingsDomain';

// `sections` is the dialog's nav: Space's panes, then the Studio modules', then About.
export const sections = [
  'Appearance',
  'Git',
  'Shared config',
  'CLI tools',
  'File types',
  'Capture',
  'Updates',
  'Mobile access',
  'Agent',
  'Data',
  'Cache',
  'Api',
  'Studio MCP',
  'Studio MCP connections',
  'Studio MCP scripts',
  'Studio MCP exec',
  'Studio MCP variables',
  'Prompts',
  'Advanced',
  'About',
] as const;
export type Section = (typeof sections)[number];

export const useSettingsStore = defineStore('settings', () => {
  const settingsState = reactive<Settings>(structuredClone(defaultSettings));
  const settingsOpen = ref(false);

  // null: no deep link pending — SettingsDialog.vue falls back to 'Appearance'. Set by
  // openSettingsAt below, read once on the dialog's own mount, and cleared when it unmounts so
  // a later plain open (TitleBar.vue's gear icon, the command palette) never inherits a stale
  // section.
  const settingsSection = ref<Section | null>(null);

  /** Opens Settings already switched to `section` (e.g. RequestSettingsPane.vue's "Edit global
   *  defaults…"). */
  function openSettingsAt(section: Section): void {
    settingsSection.value = section;
    settingsOpen.value = true;
  }

  // The data grids take `appearanceVersion` as a reactive dependency, so a font change
  // re-measures text instead of reusing stale column widths.
  const appearanceVersion = reactive({ n: 0 });

  function applyAppearance(): void {
    const { appearance } = settingsState;
    const root = document.documentElement.style;
    root.setProperty('--kira-font-family', appearance.fontFamily);
    root.setProperty('--kira-font-size', `${appearance.fontSize}px`);
    root.setProperty('--kira-row-height', `${ROW_HEIGHT_PX[appearance.rowDensity]}px`);
    // 0 = follow appearance.fontSize — git-ui's theme/git.css fallback
    // (var(--kira-graph-font-size, var(--kira-font-size))) is what "follow" actually means, so
    // removing the property (not writing 0px) is what lets that fallback apply.
    const graph = settingsState.git.graphFontSize;
    if (graph > 0) root.setProperty('--kira-graph-font-size', `${graph}px`);
    else root.removeProperty('--kira-graph-font-size');
    appearanceVersion.n++;
  }

  let unsubscribeChanged: (() => void) | null = null;

  // Loops every section `Settings` has instead of naming each one.
  function applySettings(settings: Settings): void {
    for (const key of Object.keys(settingsState) as (keyof Settings)[]) {
      Object.assign(settingsState[key], settings[key]);
    }
    applyAppearance();
  }

  async function hydrateSettings(): Promise<void> {
    // Covers a settings change made through any path other than patchSettings() below (e.g. a
    // direct IPC call).
    unsubscribeChanged?.();
    unsubscribeChanged = null;
    unsubscribeChanged = await hydrateThenSubscribe({
      snapshot: () => control.settingsGetAll(),
      subscribe: (cb) => control.onSettingsChanged(cb),
      apply: applySettings,
    });
  }

  // Applies `patch` only once the backend confirms it (settingsSet's resolved value), never
  // pre-applied: a pre-applied, later-rejected patch left other windows and the database diverged.
  async function patchSettings(patch: SettingsPatch): Promise<void> {
    const updated = await control.settingsSet(patch);
    applySettings(updated);
  }

  return {
    ...toRefs(settingsState),
    settingsOpen,
    settingsSection,
    openSettingsAt,
    hydrateSettings,
    patchSettings,
    appearanceVersion,
  };
});
