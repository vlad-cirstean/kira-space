import type { HostState, HostView } from '@shared/domain/hosts';
import { type MessageKey, t } from '@theme/i18n';

export const HOST_STATE_LABEL: Record<HostState, MessageKey> = {
  absent: 'space.hosts.state.absent.status',
  building: 'space.hosts.state.building.status',
  stopped: 'space.hosts.state.stopped.status',
  starting: 'space.hosts.state.starting.status',
  connected: 'space.hosts.state.connected.status',
  reconnecting: 'space.hosts.state.reconnecting.status',
  offline: 'space.hosts.state.offline.status',
  error: 'space.hosts.state.error.status',
};

type Tone = 'ok' | 'warn' | 'error' | 'muted';

/** Connected green; in-flight or lost link amber and pulsing; fault red; else grey. */
export const HOST_STATE_DOT: Record<HostState, { tone: Tone; pulse: boolean }> = {
  absent: { tone: 'muted', pulse: false },
  building: { tone: 'warn', pulse: true },
  stopped: { tone: 'muted', pulse: false },
  starting: { tone: 'warn', pulse: true },
  connected: { tone: 'ok', pulse: false },
  reconnecting: { tone: 'warn', pulse: true },
  offline: { tone: 'muted', pulse: false },
  error: { tone: 'error', pulse: false },
};

/** The state a summary dot shows: the worst one wins. */
const WORST: readonly HostState[] = [
  'error',
  'offline',
  'reconnecting',
  'starting',
  'building',
  'connected',
  'stopped',
  'absent',
];

export function worstState(states: readonly HostState[]): HostState {
  return WORST.find((s) => states.includes(s)) ?? 'absent';
}

/** A task can be created in the host: a stopped or absent one starts (and builds) on launch. */
export function hostLaunchable(state: HostState): boolean {
  return state === 'absent' || state === 'stopped' || state === 'starting' || state === 'connected';
}

/** The runner link is down: work waits for the host and writes are refused. */
export function hostLinkDown(state: HostState): boolean {
  return state === 'reconnecting' || state === 'offline';
}

/** The host's name; a remote Docker host says so. */
export function hostLabel(h: Pick<HostView, 'name' | 'remote'>): string {
  return h.remote ? t('space.hosts.location.remote.label', { name: h.name }) : h.name;
}
