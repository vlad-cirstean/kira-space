import { useRepos } from '../../repo/state/reposQueries';
import { useCodeReposStore } from '../../state/coderepos';

/** The name a repo shows under: its nickname, else its name, else the code repo record's name. */
export function useRepoLabel(): (codeRepoId: string) => string {
  const repos = useRepos();
  const codeReposStore = useCodeReposStore();
  return (codeRepoId) => {
    const cfg = repos.data.value?.repos.find((r) => r.codeRepoId === codeRepoId);
    return (
      cfg?.nickname || cfg?.name || codeReposStore.codeRepoRecord(codeRepoId)?.name || codeRepoId
    );
  };
}
