/** Where a host stands: its container and the link to its runner. */
export type HostState =
  | 'absent'
  | 'building'
  | 'stopped'
  | 'starting'
  | 'connected'
  | 'reconnecting'
  | 'offline'
  | 'error';

export type HostImageKind = 'kira-dev' | 'custom';

export interface HostImage {
  kind: HostImageKind;
  base?: string;
  setupScript?: string;
}

/** The fields a user edits. A null seed depth seeds the full history. */
export interface HostFields {
  name: string;
  image: HostImage;
  seedDepth: number | null;
}

/** One Docker host with its live state (HostsService.List, kira:hosts:changed). */
export interface HostView extends HostFields {
  id: string;
  kind: 'docker';
  state: HostState;
  /** Set with state `error`. */
  reason: string;
  runnerVersion: string;
  /** The container runs an older image than the last build. */
  recreatePending: boolean;
  /** The Docker daemon is reached over tcp or ssh, not a local socket or pipe. */
  remote: boolean;
}

/** One routed git op of a host (`kira-git push|pull|fetch`). A replayed op waited in the host's
 * queue while the desktop was away; a blocked one carries git's message in `reason`. */
export interface HostOpView {
  opId: number;
  op: 'push' | 'pull' | 'fetch';
  repoId: string;
  branch: string;
  state: 'running' | 'done' | 'blocked';
  reason: string;
  replayed: boolean;
  createdMs: number;
  doneMs: number;
}

/** The longest setup script the host record takes. */
export const HOST_SCRIPT_MAX_BYTES = 64 * 1024;
