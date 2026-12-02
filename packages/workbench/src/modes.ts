import type { Component } from 'vue';

// Mode content comes from a registry, mirroring the tab-kind registry; the app's
// `workbench/modes.ts` fills it. `newTab` is optional: a module with nothing to open (the
// Studio/Api modules) leaves the tab strip's own "+" slot empty (WorkbenchShellBase's own
// #new-tab), rather than every shell branching on `modeStore.active === '<id>'` to decide whether
// to show one.
//
// A discriminated union, not one shape with an optional `layout` — a module
// that fills the whole content area (the `ade` module) has no panel/start/newTab at all, so a
// single interface would leave those three either wrongly required or wrongly optional for every
// module. `FullModeDef` stays unexported since nothing outside this file needs to name it — a
// module picks it by setting `layout: 'full'` and reading `ModeDef`/`ModeRegistry`'s default second
// parameter.
export interface PanelModeDef {
  label: string;
  icon: string;
  layout?: 'panel';
  /** Mounted in the left-panel slot (WorkbenchShell.vue) — a whole self-contained panel that wraps
   *  PanelShell itself, the same way ProjectPanel.vue already does (D6). */
  panel: Component;
  /** MainView.vue's fallback when this mode has no active tab. */
  start: Component;
  /** The tab strip's own "+" for this mode, when it has one — TabStripNewButton.vue wrapped around
   *  whatever menu/action this module's own "+" opens (P128 §2.4/§2.6). */
  newTab?: Component;
  /** `false` hides the tab strip row for a module with no tabs of its own (Docker). */
  tabStrip?: false;
}

/** A module that owns the whole content area itself — no left panel, no tab strip, no tabs of its
 *  own (the `tabStripVisible`/`project-visible` gating on the shell side is what hides
 *  those rows; this variant has nothing to hand them). Kira Space's own `ade` mode is the first
 *  of these. */
interface FullModeDef {
  label: string;
  icon: string;
  layout: 'full';
  /** Rendered in the shell's own `#main` slot in place of the tab-scoped `MainView`. */
  view: Component;
}

export type ModeDef = PanelModeDef | FullModeDef;

export type ModeRegistry<M extends string, D extends ModeDef = ModeDef> = Record<M, D>;
