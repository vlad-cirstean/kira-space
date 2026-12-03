// The TypeScript mirrors of Go's model.Variable/model.Environment/model.VariableHistoryEntry and
// apivars.RevealResult. A variable is resolved for both protocols (Api* names the module).
import type { PaletteColor } from './color';

export const VARIABLE_SCOPES = ['collection', 'environment'] as const;
export type VariableScope = (typeof VARIABLE_SCOPES)[number];

// The row model, deliberately without `enabled` or `type`.
export interface ApiVariable {
  id: string;
  scope: VariableScope;
  ownerId: string;
  name: string;
  value: string;
  isSecret: boolean;
  sortOrder: number;
  description: string;
  /** A secret row whose sealed value exists; always false for a plain row. */
  secretSet: boolean;
}

// `color` is a user-assigned value from the same palette Studio's connections use (PaletteColor),
// never derived; 'none' is the default.
export interface ApiEnvironment {
  id: string;
  name: string;
  /** The environment's config file name in the api folder. */
  file: string;
  sortOrder: number;
  isActive: boolean;
  description: string;
  color: PaletteColor;
}

// D13: history is per-entry — an environment has no history of its own, only its entries do.
export interface ApiVariableHistoryEntry {
  id: string;
  variableId: string;
  value: string;
  isSecret: boolean;
  recordedAt: string;
}

export type RevealOutcome = 'revealed' | 'cancelled' | 'confirmation-required' | 'error';

export interface RevealResult {
  value: string | null;
  error: string | null;
  outcome: RevealOutcome;
}
