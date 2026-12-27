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
