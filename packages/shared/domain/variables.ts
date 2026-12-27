// TypeScript mirrors of Go's model.Variable/Environment/VariableHistoryEntry and
// environments.RevealResult.

const VARIABLE_SCOPES = ['collection', 'environment'] as const;
type VariableScope = (typeof VARIABLE_SCOPES)[number];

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

type RevealOutcome = 'revealed' | 'cancelled' | 'confirmation-required' | 'error';

export interface RevealResult {
  value: string | null;
  error: string | null;
  outcome: RevealOutcome;
}
