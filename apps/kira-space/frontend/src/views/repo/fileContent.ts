import type { FileStat } from '@shared/domain/repo';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
// RepoFileView.vue's mount() reads its file two ways (worktree or revision-pinned); this wraps both
// with the error plumbing so mount() only branches on the result.

import { control } from '../../bridge/control';
import { gitCall } from '../../repo/git/gitCall';
import { gitRepoIdFor } from '../../repo/git/hostHandlers';
import { withGitRepoHold } from '../../repo/git/repoHolds';

/**
 * A full commit id: the backend pins a branch or tag to one, so shorter hex may be a moving ref,
 * never fixed.
 */
export const FULL_COMMIT_ID = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/i;

export type FileContentResult =
  | { kind: 'found'; text: string; stat?: FileStat }
  | { kind: 'missing' | 'binary' | 'tooLarge' }
  | { kind: 'error'; message: string };

/**
 * Reads `path` from the worktree (`rev === null`) or, for a pinned tab, via `file.read`. Never
 * throws: failure returns `{ kind: 'error' }`.
 */
export async function loadFileContent(
  repoId: string,
  path: string,
  rev: string | null,
  /**
   * Worktree text a previous mount read, with its stat; when the file still matches, the backend
   * sends no content.
   */
  known?: { stat: FileStat; text: () => string },
): Promise<FileContentResult> {
  if (rev === null) {
    try {
      const content = await control.codeWorkspaceReadFile(repoId, path, known?.stat);
      if (content.kind === 'unchanged') {
        return known
          ? { kind: 'found', text: known.text(), stat: known.stat }
          : loadFileContent(repoId, path, rev);
      }
      return content.kind === 'found'
        ? { kind: 'found', text: content.text, stat: content.stat }
        : { kind: content.kind };
    } catch (err) {
      return { kind: 'error', message: errorText(err) };
    }
  }

  const gitRepoId = gitRepoIdFor(repoId);
  if (!gitRepoId) return { kind: 'error', message: t('space.repo.view.repoNotOpen.error') };
  try {
    const result = await withGitRepoHold(gitRepoId, () =>
      gitCall('file.read', { repoId: gitRepoId, rev, path }),
    );
    return result.kind === 'found'
      ? { kind: 'found', text: result.content }
      : { kind: result.kind };
  } catch (err) {
    return { kind: 'error', message: errorText(err) };
  }
}
