import type { FileRead } from '@shared/domain/repo';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import type { MenuItem } from '@workbench/state/contextMenu';
import { computed, type MaybeRefOrGetter, toValue } from 'vue';
import { control } from '../../../bridge/control';
import type { TaskFileDir, TaskFileStatus, TaskFoundPaths } from '../wire';
import { useAdeFilesUiStore } from './state/filesUi';

const launchersKey = ['adetask', 'files', 'launchers'] as const;
const filesKey = (branchId: string) => ['adetask', 'files', branchId] as const;
/** A save invalidates the status query so git badges follow. */
export const taskFilesStatusKey = (branchId: string) => [...filesKey(branchId), 'status'] as const;

/** One folder read from disk ('' is the root); refetches on mount and window focus. */
export const taskDirOptions = (branchId: string, dir: string) => ({
  queryKey: [...filesKey(branchId), 'dir', dir],
  queryFn: () => control.adeTaskFiles({ branchId, dir }),
  enabled: branchId !== '',
  staleTime: 0,
  refetchOnWindowFocus: true,
});

export function useTaskDir(branchId: MaybeRefOrGetter<string>, dir: MaybeRefOrGetter<string>) {
  return useQuery<TaskFileDir>(() => taskDirOptions(toValue(branchId), toValue(dir)));
}

/** Git status badges by path: the one listing input that asks git. Failure leaves rows unbadged. */
export function useTaskFilesStatus(branchId: MaybeRefOrGetter<string>) {
  return useQuery<TaskFileStatus>(() => {
    const id = toValue(branchId);
    return {
      queryKey: taskFilesStatusKey(id),
      queryFn: () => control.adeTaskFilesStatus({ branchId: id }),
      enabled: id !== '',
      staleTime: 0,
      refetchOnWindowFocus: true,
    };
  });
}

/** Names holding `query` anywhere in the worktree; a newer query supersedes the older. */
export function useTaskFilesFind(
  branchId: MaybeRefOrGetter<string>,
  query: MaybeRefOrGetter<string>,
) {
  return useQuery<TaskFoundPaths>(() => {
    const id = toValue(branchId);
    const q = toValue(query);
    return {
      queryKey: [...filesKey(id), 'find', q],
      queryFn: () => control.adeTaskFilesFind(id, q),
      enabled: id !== '' && q !== '',
      staleTime: 0,
      placeholderData: keepPreviousData,
    };
  });
}

/** One worktree file; an unchanged answer to a refetch keeps the prior text. */
export function useTaskFileRead(
  branchId: MaybeRefOrGetter<string>,
  path: MaybeRefOrGetter<string>,
) {
  const queryClient = useQueryClient();
  return useQuery<FileRead>(() => {
    const id = toValue(branchId);
    const p = toValue(path);
    const queryKey = [...filesKey(id), 'read', p];
    return {
      queryKey,
      queryFn: async () => {
        const prev = queryClient.getQueryData<FileRead>(queryKey);
        const ifStat = prev?.kind === 'found' ? prev.stat : undefined;
        const next = await control.adeTaskFileRead(id, p, ifStat);
        return next.kind === 'unchanged' && prev ? prev : next;
      },
      enabled: id !== '' && p !== '',
      staleTime: 0,
      refetchOnWindowFocus: true,
      // A remount re-reads: the editor is rebuilt, so nothing is kept past unmount.
      gcTime: 0,
    };
  });
}

/** Shared by the viewer and a search reveal. */
export const taskFileTabId = (branchId: string, path: string): string =>
  `ade-file:${branchId}:${path}`;

const REVEAL_LABEL = {
  finder: 'space.ade.files.reveal.finder.label',
  explorer: 'space.ade.files.reveal.explorer.label',
  fileManager: 'space.ade.files.reveal.fileManager.label',
} as const;

/** The picker label of a branch row's worktree: the repo's main when the row has none. */
export function branchTargetLabel(x: { repo: string; branch: string; main: boolean }): string {
  return x.main
    ? t('space.ade.files.target.main.label', { repo: x.repo })
    : t('common.dotPair.label', { first: x.repo, second: x.branch });
}

/** The Reveal label key of a launcher kind that offers one. */
export const revealLabelKey = (kind: keyof typeof REVEAL_LABEL) => REVEAL_LABEL[kind];

/** What this build opens a worktree with. Fixed for the process lifetime: the query client
 *  default keeps it fresh. */
export function useTaskFileLaunchers() {
  return useQuery({
    queryKey: [...launchersKey],
    queryFn: () => control.adeTaskFilesLaunchers(),
  });
}

/** A rel path of '' is the worktree root. */
export function useTaskFileLaunch(branchId: MaybeRefOrGetter<string>) {
  const filesUi = useAdeFilesUiStore();
  const launchers = useQuery({
    queryKey: [...launchersKey],
    // The query client default keeps it fresh.
    queryFn: () => control.adeTaskFilesLaunchers(),
  });
  const revealer = computed(() => launchers.data.value?.reveal ?? 'none');
  const canReveal = computed(() => revealer.value !== 'none');
  const canOpenEditor = computed(() => launchers.data.value?.editor === true);
  const onError = (err: unknown) => {
    filesUi.launchError[toValue(branchId)] = errorText(err);
  };
  const onMutate = () => {
    delete filesUi.launchError[toValue(branchId)];
  };
  const reveal = useMutation({
    mutationFn: (path: string) => control.adeTaskFileReveal(toValue(branchId), path),
    onMutate,
    onError,
  });
  const openInEditor = useMutation({
    mutationFn: (path: string) => control.adeTaskFileOpenInEditor(toValue(branchId), path),
    onMutate,
    onError,
  });

  function revealLabel(): string {
    const kind = revealer.value;
    return kind === 'none' ? '' : t(revealLabelKey(kind));
  }
  const targetOf = (path: string) =>
    t(path === '' ? 'common.worktree.label' : 'space.ade.files.target.file.label');
  function revealTooltip(path: string): string {
    return t('common.dashPair.label', { first: revealLabel(), second: targetOf(path) });
  }
  function editorTooltip(path: string): string {
    return t('common.dashPair.label', {
      first: t('space.ade.files.openInEditor.label'),
      second: targetOf(path),
    });
  }
  /** Context-menu entries for the row at `path`; empty when this build offers neither action. */
  function menuItems(path: string): MenuItem[] {
    const items: MenuItem[] = [];
    if (canReveal.value) {
      items.push({
        type: 'item',
        id: 'reveal',
        label: revealLabel(),
        icon: 'folder-opened',
        run: () => reveal.mutate(path),
      });
    }
    if (canOpenEditor.value) {
      items.push({
        type: 'item',
        id: 'open-in-editor',
        label: t('space.ade.files.openInEditor.label'),
        icon: 'code',
        run: () => openInEditor.mutate(path),
      });
    }
    return items;
  }

  return {
    canReveal,
    canOpenEditor,
    revealLabel,
    reveal: (path: string) => reveal.mutate(path),
    openInEditor: (path: string) => openInEditor.mutate(path),
    revealTooltip,
    editorTooltip,
    menuItems,
  };
}
