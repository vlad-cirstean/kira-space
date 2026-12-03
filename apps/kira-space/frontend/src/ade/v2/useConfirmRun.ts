import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { watch } from 'vue';

/** `run` resolves with an error message (or rejects) to keep the dialog open, `null` on success;
 * `confirm` closes via `onDone`. */
export function useConfirmRun(
  open: () => boolean,
  run: () => Promise<string | null>,
  onDone: () => void,
) {
  const action = useAsyncAction(async () => {
    const message = await run();
    if (message !== null) throw new Error(message);
  });
  watch(open, (o) => {
    if (o) action.reset();
  });
  async function confirm(): Promise<void> {
    if (action.pending.value) return;
    if (await action.run()) onDone();
  }
  return { busy: action.pending, error: action.error, confirm };
}
