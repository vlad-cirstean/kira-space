import { t } from '@theme/i18n';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { onScopeDispose, watch } from 'vue';
import { control } from '../../bridge/control';
import { useFileEditStore } from '../../state/fileEdit';

/**
 * Tells the shell how many files this window holds with unsaved edits, so closing the window or
 * quitting asks first; answers a held close with the discard prompt. Called once from App setup.
 */
export function useUnsavedClose(): void {
  const store = useFileEditStore();
  const confirmDialog = useConfirmDialogStore();
  watch(
    () => store.dirtyCount,
    (count) => fireAndForget(control.lifecycleSetUnsaved(count), 'window'),
    { immediate: true },
  );
  const off = control.onWindowCloseHeld(async () => {
    const ok = await confirmDialog.confirm({
      title: t('space.windowClose.discard.title'),
      message: t('space.windowClose.discard.body', { count: store.dirtyCount }),
      confirmLabel: t('common.action.discard.label'),
      tone: 'danger',
    });
    if (!ok) return;
    // The last window hides, not closes: its page keeps the drafts unless they go now.
    store.discardDrafts();
    fireAndForget(control.lifecycleCloseDiscarding(), 'window');
  });
  onScopeDispose(off);
}
