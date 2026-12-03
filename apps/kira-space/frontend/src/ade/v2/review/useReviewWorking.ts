import type { AgentEvent } from '@shared/domain/agent';
import { queryOptions, useMutation, useQuery } from '@tanstack/vue-query';
import { tryOnScopeDispose, useDebounceFn, useWindowFocus } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { queryClient } from '@workbench/state/queryClient';
import { type MaybeRefOrGetter, toValue, watch } from 'vue';
import { control } from '../../../bridge/control';
import { useBoard } from '../readQueries';
import type { Board, ReviewWindowTarget, ReviewWorkingMarkArgs } from '../wire';

// Uncommitted files of a review window's branch worktree and each diff; one key prefix, so one
// invalidation re-reads all.
const reviewWorkingPrefix = ['adetask', 'reviewWorking'] as const;

const reviewWorkingKey = (branchId: string) => [...reviewWorkingPrefix, branchId] as const;

/** Re-reads the uncommitted list and every open diff; a refused write calls it to show the disk. */
export function invalidateReviewWorking(): Promise<void> {
  return queryClient.invalidateQueries({ queryKey: reviewWorkingPrefix });
}

export function reviewWorkingDiffOptions(branchId: string, path: string) {
  return queryOptions({
    queryKey: [...reviewWorkingKey(branchId), 'diff', path] as const,
    queryFn: () => control.adeTaskReviewWorkingDiff({ branchId, path }),
    staleTime: 0,
  });
}

export function useReviewWorking(branchId: MaybeRefOrGetter<string>) {
  return useQuery({
    queryKey: [...reviewWorkingPrefix, branchId] as const,
    queryFn: () => control.adeTaskReviewWorking({ branchId: toValue(branchId) }),
  });
}

export function useReviewWorkingDiff(
  branchId: MaybeRefOrGetter<string>,
  path: MaybeRefOrGetter<string>,
) {
  return useQuery({
    queryKey: [...reviewWorkingPrefix, branchId, 'diff', path] as const,
    queryFn: () =>
      control.adeTaskReviewWorkingDiff({ branchId: toValue(branchId), path: toValue(path) }),
    enabled: () => toValue(branchId) !== '',
  });
}

/** Marks uncommitted files reviewed or not; list and diffs re-read after. */
export function useReviewWorkingMark() {
  return useMutation({
    mutationFn: (args: ReviewWorkingMarkArgs) => control.adeTaskReviewWorkingMark(args),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: reviewWorkingPrefix }),
  });
}

const MAX_STAMP_PATHS = 5000;

/** Polls a stat stamp of listed files; a change re-reads the uncommitted list, catching edits no
 * hook announced. Kept outside `reviewWorkingPrefix`. */
export function useReviewWorkingStamp(
  branchId: MaybeRefOrGetter<string>,
  paths: MaybeRefOrGetter<readonly string[]>,
  enabled: MaybeRefOrGetter<boolean>,
): void {
  const stamp = useQuery({
    queryKey: ['adetask', 'reviewStamp', branchId] as const,
    queryFn: () =>
      control.adeTaskReviewWorkingStamp({
        branchId: toValue(branchId),
        paths: toValue(paths).slice(0, MAX_STAMP_PATHS),
      }),
    refetchInterval: TIMING.reviewStamp,
    enabled: () => toValue(branchId) !== '' && toValue(enabled),
  });
  watch(
    () => stamp.data.value?.stamp,
    (now, was) => {
      if (was !== undefined && now !== was) void invalidateReviewWorking();
    },
  );
}

const SETTLE_EVENTS = new Set(['PostToolUse', 'Stop']);

function isInside(cwd: string, root: string): boolean {
  return root !== '' && (cwd === root || cwd.startsWith(`${root}/`));
}

/** Tip and dirty paths of the window's branch: what moves its uncommitted list on a board push. */
function branchSignature(board: Board | undefined, branchId: string | undefined): string | null {
  const branch = board?.branches.find((b) => b.id === branchId);
  if (!branch) return null;
  return `${branch.tip}\n${branch.dirty.map((d) => `${d.code} ${d.path}`).join('\n')}`;
}

/** Keeps uncommitted queries fresh on this branch's tip or dirty-path change, window focus and
 * worktree agent activity; other tasks' pushes are ignored. */
export function useReviewWorkingSync(target: () => ReviewWindowTarget | null): void {
  const board = useBoard();
  const invalidate = (): void => {
    void invalidateReviewWorking();
  };
  const invalidateSoon = useDebounceFn(invalidate, TIMING.fileSettle);
  const focused = useWindowFocus();
  watch(focused, (now, was) => {
    if (now && !was) invalidate();
  });
  watch(
    () => branchSignature(board.data.value, target()?.branchId),
    (now, was) => {
      if (was !== null && now !== was) void invalidateSoon();
    },
  );
  const stops = [
    control.onAgentEvent((event: AgentEvent) => {
      const root = target()?.worktree ?? '';
      if (SETTLE_EVENTS.has(event.event) && isInside(event.cwd, root)) void invalidateSoon();
    }),
  ];
  tryOnScopeDispose(() => {
    for (const stop of stops) stop();
  });
}
