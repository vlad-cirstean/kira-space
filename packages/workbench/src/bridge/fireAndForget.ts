import { toCodedError } from './codedError';
import { logWarn } from './log';

/** Runs a call nobody waits on; a rejection logs and shows no UI, so it is never unhandled. */
export function fireAndForget(promise: Promise<unknown>, scope: string): void {
  promise.catch((err: unknown) => {
    const e = toCodedError(err);
    logWarn(scope, `${e.code ?? 'E_INTERNAL'}: ${e.message}`);
  });
}
