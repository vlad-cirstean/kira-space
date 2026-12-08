import type { HostState } from '@shared/domain/hosts';
import type { MessageKey } from '@theme/i18n';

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
