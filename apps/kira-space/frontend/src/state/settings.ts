import { ROW_HEIGHT_PX } from '@workbench/lib/rowHeight';
import { hydrateThenSubscribe } from '@workbench/state/hydrateThenSubscribe';
import { defineStore } from 'pinia';
import { reactive, ref, toRefs } from 'vue';
import { control } from '../bridge/control';
import { defaultSettings, type Settings, type SettingsPatch } from './settingsDomain';

// `sections` is the dialog nav: Space panes, Studio module panes, then About.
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

  // null: no deep link pending. Read once on mount, cleared on unmount, so a plain open never
  // inherits a stale section.
  const settingsSection = ref<Section | null>(null);

  /** Opens Settings already on `section`. */
  function openSettingsAt(section: Section): void {
    settingsSection.value = section;
    settingsOpen.value = true;
  }

  // Data grids take `appearanceVersion` as a reactive dependency, so a font change re-measures
  // instead of reusing stale widths.
  const appearanceVersion = reactive({ n: 0 });

  function applyAppearance(): void {
    const { appearance } = settingsState;
    const root = document.documentElement.style;
    root.setProperty('--kira-font-family', appearance.fontFamily);
    root.setProperty('--kira-font-size', `${appearance.fontSize}px`);
    root.setProperty('--kira-row-height', `${ROW_HEIGHT_PX[appearance.rowDensity]}px`);
    // 0 = follow appearance.fontSize: git-ui's theme/git.css fallback applies only when the
    // property is removed, not written as 0px.
    const graph = settingsState.git.graphFontSize;
    if (graph > 0) root.setProperty('--kira-graph-font-size', `${graph}px`);
    else root.removeProperty('--kira-graph-font-size');
    appearanceVersion.n++;
  }

  let unsubscribeChanged: (() => void) | null = null;

  function applySettings(settings: Settings): void {
    for (const key of Object.keys(settingsState) as (keyof Settings)[]) {
      Object.assign(settingsState[key], settings[key]);
    }
    applyAppearance();
  }

  async function hydrateSettings(): Promise<void> {
    // Covers settings changed outside patchSettings() (e.g. direct IPC).
    unsubscribeChanged?.();
    unsubscribeChanged = null;
    unsubscribeChanged = await hydrateThenSubscribe({
      snapshot: () => control.settingsGetAll(),
      subscribe: (cb) => control.onSettingsChanged(cb),
      apply: applySettings,
    });
  }

  // Applies `patch` only once the backend confirms (settingsSet's value): pre-applying a
  // later-rejected patch diverged windows and database.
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
