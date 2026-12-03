import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import type { DetailActions } from '../state/detailActions.ts';

/** Shared by `CommitMeta.vue`'s header action and `ReviewCommitRow.vue`'s row action: one awaited `openAllChanges`,
 *  announced either way (never a silent partial success or swallowed rejection). */
export async function openAllChangesAnnounced(
  actions: Pick<DetailActions, 'openAllChanges' | 'announce'>,
  target: { sha: string; parentIndex: number | undefined },
): Promise<void> {
  try {
    const { opened, failed, mode } = await actions.openAllChanges(target);
    actions.announce(
      failed === 0
        ? t(
            mode === 'multiDiff' ? 'git.detail.openAll.announce' : 'git.detail.openFiles.announce',
            {
              count: opened,
            },
          )
        : t('git.detail.openPartial.announce', { opened, total: opened + failed, failed }),
    );
  } catch (err) {
    actions.announce(t('git.detail.openAll.error', { error: errorText(err) }));
  }
}
