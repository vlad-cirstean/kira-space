import type { AppMode } from './mode';
import type { ShortcutId } from './shortcuts';

/** The global chords whose effect follows the active module. */
export type ModuleAction = Extract<
  ShortcutId,
  'app.new' | 'app.newAlternate' | 'app.import' | 'app.environments'
>;

/**
 * Per module, the chords its dispatcher handles; data only, so a package can name a hint without
 * importing the app.
 */
export const MODULE_SHORTCUTS = {
  studio: ['app.new', 'app.import', 'app.environments'],
  api: ['app.new', 'app.newAlternate', 'app.import', 'app.environments'],
  automations: ['app.new', 'app.newAlternate', 'app.environments'],
  ade: ['app.new', 'app.environments'],
  git: ['app.new', 'app.environments'],
} as const satisfies Partial<Record<AppMode, readonly ModuleAction[]>>;

export type MappedModule = keyof typeof MODULE_SHORTCUTS;

/** A control's shortcut hint for a module's chord; an unmapped pair is a type error. */
export function moduleShortcut<
  M extends MappedModule,
  A extends (typeof MODULE_SHORTCUTS)[M][number],
>(_mode: M, action: A): A {
  return action;
}
