import type { AppMode } from './mode';

// 'repo' is a sentinel: the workspace comes from the record's own workspaceId, not the kind.
export type TabScope = AppMode | 'repo';
