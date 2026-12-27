/** One name as a send reads it; a secret carries no value. `source` names its layer. */
export interface EffectiveVariable {
  name: string;
  value: string;
  isSecret: boolean;
  secretSet: boolean;
  description: string;
  source: 'environment' | 'collection';
}
