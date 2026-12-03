import type { Component } from 'vue';

// Mode registry, filled by the app's `workbench/modes.ts`. A union keyed on `layout`: a full-area
// module (`ade`) has no panel, start or newTab, which one interface would leave wrongly optional.
export interface PanelModeDef {
  label: string;
  icon: string;
  layout?: 'panel';
  /** Left-panel slot content (WorkbenchShell.vue): a self-contained panel that wraps
   * PanelShell itself. */
  panel: Component;
  /** MainView.vue's fallback when this mode has no active tab. */
  start: Component;
  /** The tab strip's "+" for this mode, when it has one (TabStripNewButton.vue around the
   * module's menu or action). */
  newTab?: Component;
  /** `false` hides the tab strip row for a module with no tabs of its own (Docker). */
  tabStrip?: false;
}

/** A module owning the whole content area: no left panel, tab strip or tabs (the shell's
 * gating hides those rows). Kira Space's `ade` is the first. */
interface FullModeDef {
  label: string;
  icon: string;
  layout: 'full';
  /** Rendered in the shell's own `#main` slot in place of the tab-scoped `MainView`. */
  view: Component;
}

export type ModeDef = PanelModeDef | FullModeDef;

export type ModeRegistry<M extends string, D extends ModeDef = ModeDef> = Record<M, D>;
