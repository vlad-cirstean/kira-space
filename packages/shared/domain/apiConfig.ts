// Mirrors bridge.ApiConfigView: the Api module's collection and environment files and secret
// names; never a secret value.

import type { McpReviewResults } from './connection';

export interface ApiFileProblem {
  line: number;
  message: string;
}

export interface ApiConfigFile {
  file: string;
  kind: 'collection' | 'environment';
  path: string;
  name: string;
  problem: ApiFileProblem | null;
  lastGood: boolean;
  skipped: ApiSkippedItem[];
}

/** Mirrors apifiles.SkippedView. */
export interface ApiSkippedItem {
  line: number;
  index: number;
  id: string;
  name: string;
  message: string;
}

/** Whose namespace holds a secret: collections ('api') or environments. */
export type ApiSecretOwner = 'api' | 'environments';

export interface ApiSecret {
  owner: ApiSecretOwner;
  name: string;
  set: boolean;
  referenced: boolean;
}

export interface ApiConfigView {
  dir: string;
  environmentsDir: string;
  files: ApiConfigFile[];
  secrets: ApiSecret[];
  storage: {
    available: boolean;
    backend: string;
    insecureFallback: boolean;
    reason: string | null;
  };
}

export interface ApiFileDetail {
  file: string;
  kind: 'collection' | 'environment';
  path: string;
  text: string;
  hash: string;
  problem: ApiFileProblem | null;
  lastGood: boolean;
  editable: boolean;
}

export interface ApiFileVariable {
  name: string;
  value?: string;
  secret?: string;
  description?: string;
  agent?: boolean;
  agentHosts?: string[];
}

export interface ApiEnvironmentFileModel {
  name: string;
  description?: string;
  color?: string;
  agentAutoApproveReads?: boolean;
  agentReview?: { read?: McpReviewResults; write?: McpReviewResults };
  variables?: ApiFileVariable[];
}

export interface ApiAgentEnvironment {
  id: string;
  name: string;
  description: string;
  color: string;
  autoApproveReads: boolean;
  variables: { name: string; secret: boolean; hosts?: string[] }[];
}

export interface ApiCollectionFileModel {
  name: string;
  variables?: ApiFileVariable[];
  items?: unknown[];
}

export interface ApiFormResult {
  text: string;
  value: ApiEnvironmentFileModel | ApiCollectionFileModel | null;
  problem: { line: number; col?: number; path?: string; message: string } | null;
}

/** One edit of VariablesEditService.Edit; mirrors environments.VariableEdit. */
export interface ApiVariableEdit {
  scope: 'collection' | 'environment';
  ownerId: string;
  op: 'set' | 'unset' | 'rename' | 'lock' | 'unlock' | 'describe' | 'share' | 'move';
  name: string;
  newName?: string;
  value?: string;
  secretValue?: string;
  description?: string;
  agent?: boolean;
  agentHosts?: string[];
  before?: string;
}

export interface ApiUnlockResult {
  outcome: 'done' | 'cancelled' | 'confirmation-required';
  view: ApiConfigView | null;
}
