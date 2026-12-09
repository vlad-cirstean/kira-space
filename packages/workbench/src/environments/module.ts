import type {
  ApiAgentEnvironment,
  ApiConfigView,
  ApiFileDetail,
  ApiFormResult,
  ApiSecretOwner,
  ApiUnlockResult,
  ApiVariableEdit,
} from '@shared/domain/apiConfig';
import type { PaletteColor } from '@shared/domain/color';
import type { EffectiveVariable, Environment } from '@shared/domain/environments';
import type { SecretStorageStatus } from '@shared/domain/secrets';
import type {
  ApiVariable,
  ApiVariableHistoryEntry,
  RevealResult,
  VariableScope,
} from '@shared/domain/variables';
import type { FormEdit } from '../config/configForm';

// What the environments surface needs from the app, set once at startup: a package cannot import
// app code. A module singleton, not provide/inject, because the store and loaders run outside any
// component.

export interface EnvironmentsCollection {
  id: string;
  name: string;
  file: string;
}

export interface EnvironmentsSeam {
  list(): Promise<Environment[]>;
  create(name: string, description: string, color: PaletteColor): Promise<Environment>;
  remove(id: string): Promise<void>;
  duplicate(id: string): Promise<Environment>;
  reorder(ids: string[]): Promise<void>;
  /** '' selects no environment. */
  setActive(id: string): Promise<void>;
  /** What a send in the collection reads when `environmentId` is the caller's active one. */
  effective(collectionId: string, environmentId: string): Promise<EffectiveVariable[]>;
  variables(scope: VariableScope, ownerId: string): Promise<ApiVariable[]>;
  history(variableId: string): Promise<ApiVariableHistoryEntry[]>;
  reveal(variableId: string, confirmed: boolean): Promise<RevealResult>;
  revealHistory(historyId: string, confirmed: boolean): Promise<RevealResult>;
  edit(edits: ApiVariableEdit[]): Promise<ApiConfigView>;
  unlock(edits: ApiVariableEdit[], confirmed: boolean): Promise<ApiUnlockResult>;
  configView(): Promise<ApiConfigView>;
  setSecret(owner: ApiSecretOwner, name: string, value: string): Promise<ApiConfigView>;
  deleteSecret(owner: ApiSecretOwner, name: string): Promise<ApiConfigView>;
  agentAccess(): Promise<ApiAgentEnvironment[]>;
  file(file: string): Promise<ApiFileDetail>;
  saveFile(file: string, text: string, baseHash: string): Promise<ApiFileDetail>;
  form(file: string, text: string, edits: FormEdit[]): Promise<ApiFormResult>;

  // The host's side.
  /** An incognito tab's environment pick stays in memory. */
  isIncognito(tabId: string): boolean;
  secretStorage(): SecretStorageStatus | null;
  /** Collections whose defaults the editor shows as a column. */
  collections(): readonly EnvironmentsCollection[];
  createCollection(): void;
  /** Opens the host's search for uses of a variable name. */
  findUsages(name: string): void;
  /** Whether the app-wide agent setting makes a response class review by default. */
  agentReviewOn(cls: 'read' | 'write'): boolean;
  /** Opens (or focuses) the editor tab; a collection id points its default column. */
  openEditor(collectionId?: string): void;
}

let seam: EnvironmentsSeam | null = null;

export function provideEnvironmentsModule(next: EnvironmentsSeam): void {
  seam = next;
}

export function useEnvironmentsModule(): EnvironmentsSeam {
  if (!seam) throw new Error('useEnvironmentsModule: no EnvironmentsSeam provided');
  return seam;
}
