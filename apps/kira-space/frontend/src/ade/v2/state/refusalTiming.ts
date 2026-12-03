import { TIMING } from '@workbench/behaviour/timing';

/** Times an op's last bridge call; `prompt()` is true when it ended before the slow-op mark, so a
 * refusal may reopen its dialog. */
export function timedCall<T>(call: () => Promise<T>): {
  call: () => Promise<T>;
  prompt: () => boolean;
} {
  let took = 0;
  return {
    call: async () => {
      const began = Date.now();
      try {
        return await call();
      } finally {
        took = Date.now() - began;
      }
    },
    prompt: () => took < TIMING.slowOp,
  };
}
