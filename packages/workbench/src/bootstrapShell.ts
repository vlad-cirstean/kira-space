import { type QueryClient, VueQueryPlugin } from '@tanstack/vue-query';
import { CONFIRM_DISCARD_KEY, type ConfirmDiscard } from '@theme/components/ui/dialog';
import type { App } from 'vue';
import { useConfirmDialogStore } from './state/confirmDialog';

// Theme dialogs cannot import the confirm store, so the shell hands them a discard confirm built on
// it.
const confirmDiscard: ConfirmDiscard = ({ title, body, confirmLabel }) =>
  useConfirmDialogStore().confirm({ title, message: body, confirmLabel, tone: 'danger' });

// `useAsyncAction` is a TanStack mutation, so every app running one needs a client; call before
// `mount`, after `app.use(pinia)`.
export function provideShellServices(app: App, queryClient: QueryClient): void {
  app.use(VueQueryPlugin, { queryClient });
  app.provide(CONFIRM_DISCARD_KEY, confirmDiscard);
}
