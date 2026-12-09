// Mirrors environments.Binding and environments.EffectiveVariable. Wire shapes live in Go; these
// are types, not guards, apart from the binding a tab persists.
import { z } from 'zod';
import type { PaletteColor } from './color';

/** No environment: the default of every consumer. */
export const BINDING_OFF = 'off';
/** The app-wide active environment at use time. */
export const BINDING_ACTIVE = 'active';

/**
 * What a consumer reads: 'off', 'active' or an environment id (its file stem). A tab stored before
 * bindings existed follows the active environment; drop that default at v0.4.0.
 */
export const bindingSchema = z.string().default(BINDING_ACTIVE);
export type Binding = string;

/** An environment is a named, coloured set of variables, global to the app. */
export interface Environment {
  id: string;
  name: string;
  /** The environment's config file name in the environments folder; its stem is the binding id. */
  file: string;
  sortOrder: number;
  isActive: boolean;
  description: string;
  color: PaletteColor;
}

/** The stem of an environment's file: what a binding pins. */
export function environmentStem(env: Pick<Environment, 'file'>): string {
  return env.file.replace(/\.environment\.yaml$/, '');
}

/** One name as a send reads it; a secret carries no value. `source` names its layer. */
export interface EffectiveVariable {
  name: string;
  value: string;
  isSecret: boolean;
  secretSet: boolean;
  description: string;
  source: 'environment' | 'collection';
}
