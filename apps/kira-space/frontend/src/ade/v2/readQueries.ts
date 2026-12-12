import { useQuery } from '@tanstack/vue-query';
import { type Hue, hueOfSlot } from '@theme/colour';
import type { MaybeRefOrGetter } from 'vue';
import { computed, toValue } from 'vue';
import { useAdeReader } from './reader';
import type { HistoryEntry, LogKind } from './wire';

// Push-driven read side of the ADE queries: staleTime is Infinity and `installAdeReadSignals`
// invalidates; `shallow` queries replace the whole value per fetch.

export const boardKey = ['adetask', 'board'] as const;
export const historyKey = ['adetask', 'history'] as const;
export const changeRequestsKey = ['adetask', 'changeRequests'] as const;
export const workflowsKey = ['adetask', 'workflows'] as const;
export const logKey = (kind: LogKind, id: string) => ['adetask', 'log', kind, id] as const;
export const runSandboxKey = ['ade', 'runSandbox'] as const;
export const sessionsKey = ['adetask', 'sessions'] as const;
export const panelForwardPrefix = ['adetask', 'panelForward'] as const;
export const timelinePrefix = ['adetask', 'timeline'] as const;
export const repoNamesKey = ['adetask', 'repoNames'] as const;
const archivedKey = ['adetask', 'archived'] as const;
export const archivedTaskKey = (taskId: string) => [...archivedKey, taskId] as const;
const hostProvidersKey = ['adetask', 'hostProviders'] as const;

export function useBoard() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: boardKey,
    shallow: true,
    queryFn: () => reader.board(),
  });
}

/** The Docker host a task runs in; undefined for a Local task or before the board loads. */
export function useTaskHostId(taskId: () => string) {
  const board = useBoard();
  return computed(
    () => board.data.value?.tasks.find((x) => x.id === taskId())?.hostId || undefined,
  );
}

/** A live task's band hue; null for an archived or unknown task or before the board loads. */
export function useTaskHue(taskId: () => string | null | undefined) {
  const board = useBoard();
  return computed<Hue | null>(() => {
    const task = board.data.value?.tasks.find((x) => x.id === taskId());
    return task ? hueOfSlot(task.color) : null;
  });
}

const NO_HISTORY: HistoryEntry[] = [];

/** Archived tasks, a query of their own: a board push does not carry them; the push flag
 * `history` refetches. */
export function useBoardHistory() {
  const reader = useAdeReader();
  const history = useQuery({
    queryKey: historyKey,
    shallow: true,
    queryFn: () => reader.history(),
  });
  return computed(() => history.data.value?.history ?? NO_HISTORY);
}

export function useChangeRequests() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: changeRequestsKey,
    shallow: true,
    queryFn: () => reader.changeRequests(),
  });
}

export function useWorkflows() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: workflowsKey,
    shallow: true,
    queryFn: () => reader.workflows(),
  });
}

export function useSessions() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: sessionsKey,
    shallow: true,
    queryFn: () => reader.sessions(),
  });
}

/** Every registered code host provider; static for the app's life, never invalidated. */
export function useGitHostProviders() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: hostProvidersKey,
    queryFn: () => reader.hostProviders(),
  });
}

/** Repo names for read-only clients; the desktop reads the full repo settings elsewhere. */
export function useRepoNames() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: repoNamesKey,
    queryFn: () => reader.repos(),
  });
}

/** One log from its first chunk; the log push appends to this cache. */
export function useLog(kind: MaybeRefOrGetter<LogKind>, id: MaybeRefOrGetter<string>) {
  const reader = useAdeReader();
  return useQuery(() => ({
    queryKey: logKey(toValue(kind), toValue(id)),
    queryFn: () => reader.readLog({ kind: toValue(kind), id: toValue(id), afterSeq: 0 }),
    gcTime: 30_000,
  }));
}

const ARCHIVED_STALE_MS = 60_000;

/** An archived task and its branch rows (no host calls); immutable while archived, so board pushes
 * skip it. Restore drops it. */
export function useArchivedTask(taskId: MaybeRefOrGetter<string | null>) {
  const reader = useAdeReader();
  return useQuery(() => {
    const id = toValue(taskId);
    return {
      queryKey: archivedTaskKey(id ?? ''),
      queryFn: () => reader.archivedTask({ taskId: id ?? '' }),
      enabled: id !== null,
      staleTime: ARCHIVED_STALE_MS,
    };
  });
}

/** The task's step list, derived rail and events; a board push refetches it. */
export function useTaskTimeline(taskId: MaybeRefOrGetter<string>) {
  const reader = useAdeReader();
  return useQuery({
    queryKey: [...timelinePrefix, taskId] as const,
    queryFn: () => reader.timeline({ taskId: toValue(taskId) }),
  });
}
