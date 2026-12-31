import { useQuery } from '@tanstack/vue-query';
import type { MaybeRefOrGetter } from 'vue';
import { toValue } from 'vue';
import { useAdeReader } from './reader';
import type { LogKind } from './wire';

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
export const taskReviewPrefix = ['adetask', 'taskReview'] as const;
const hostProvidersKey = ['adetask', 'hostProviders'] as const;

export function useBoard() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: boardKey,
    shallow: true,
    queryFn: () => reader.board(),
  });
}

export function useChangeRequests() {
  const reader = useAdeReader();
  return useQuery({
    queryKey: changeRequestsKey,
    shallow: true,
    queryFn: () => reader.changeRequests(),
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

/** The task's step list, derived rail and events; a board push refetches it. */
export function useTaskTimeline(taskId: MaybeRefOrGetter<string>) {
  const reader = useAdeReader();
  return useQuery({
    queryKey: [...timelinePrefix, taskId] as const,
    queryFn: () => reader.timeline({ taskId: toValue(taskId) }),
  });
}

/** The task's review comment threads; a review push refetches it. */
export function useTaskReviewComments(taskId: MaybeRefOrGetter<string>) {
  const reader = useAdeReader();
  return useQuery({
    queryKey: [...taskReviewPrefix, taskId] as const,
    queryFn: () => reader.taskReviewComments({ taskId: toValue(taskId) }),
  });
}
