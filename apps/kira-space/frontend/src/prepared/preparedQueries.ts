import { useMutation } from '@tanstack/vue-query';
import { queryClient } from '@workbench/state/queryClient';
import { control } from '../bridge/control';

/** Takes the text behind a prepared prompt; Go hands it out once, so a second take is not found. */
export function useTakePrepared() {
  return useMutation({ mutationFn: (ref: string) => control.preparedTake(ref) }, queryClient);
}
