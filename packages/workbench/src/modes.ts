import type { Component } from 'vue';

// Mode registry, filled by `workbench/modes.ts`; a union on `layout`, since a full-area module
// (`ade`) has no panel, start or newTab.
export interface PanelModeDef {
  label: string;
  icon: string;
  layout?: 'panel';
  /** Left-panel slot content: a self-contained panel wrapping PanelShell itself. */
  panel: Component;
  /** MainView.vue's fallback when this mode has no active tab. */
  start: Component;
  /** The tab strip's "+" for this mode, when it has one. */
  newTab?: Component;
  /** `false` hides the tab strip row for a module with no tabs of its own (Docker). */
  tabStrip?: false;
}

/** A module owning the whole content area: no left panel, tab strip or tabs. Kira Space's `ade` is
 * the first. */
interface FullModeDef {
  label: string;
  icon: string;
  layout: 'full';
  /** Rendered in the shell's own `#main` slot in place of the tab-scoped `MainView`. */
  view: Component;
}

export type ModeDef = PanelModeDef | FullModeDef;

export type ModeRegistry<M extends string, D extends ModeDef = ModeDef> = Record<M, D>;
