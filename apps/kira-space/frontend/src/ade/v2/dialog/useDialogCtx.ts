import { computed } from 'vue';
import { useRepos } from '../../../repo/state/reposQueries';
import { useCodeReposStore } from '../../../state/coderepos';
import { previewPlain } from '../board/previewText';
import { usePlanModel } from '../plan/usePlanModel';
import { useAdePromptPreview } from '../queries';
import type { RepoState } from '../wire';
import type { DialogCtx } from './compose';

export function useDialogCtx() {
  const { model, sessions, repoLabel } = usePlanModel();
  const repos = useRepos();
  const codeRepos = useCodeReposStore();
  const note = useAdePromptPreview('headless.space.suffix', () => ({}));

  return computed((): DialogCtx | null => {
    const m = model.value;
    if (!m) return null;
    const states = new Map<string, RepoState>(m.board.repos.map((r) => [r.codeRepoId, r]));
    return {
      spaceNote: previewPlain(note.data.value?.parts ?? []),
      graph: m.view.graph,
      sessions: sessions.value,
      worktreeBasePath: m.board.worktreeBasePath,
      repoState: (id) => ({
        mainName: states.get(id)?.mainName ?? '',
        remote: states.get(id)?.remote ?? '',
      }),
      repo: (id) => {
        const cfg = repos.data.value?.repos.find((r) => r.codeRepoId === id);
        const rec = codeRepos.codeRepoRecord(id);
        return {
          nick: repoLabel(id),
          name: cfg?.name ?? rec?.name ?? id,
          root: cfg?.path ?? rec?.root ?? '',
        };
      },
      taskTitle: (id) => m.cardFor(id)?.title ?? '',
    };
  });
}
