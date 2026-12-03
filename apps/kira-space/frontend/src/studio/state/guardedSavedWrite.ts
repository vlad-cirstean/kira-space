import { errorText } from '@workbench/bridge/codedError';
import { confirmOverwrite, isChangedConflict } from './confirmOverwrite';

// A saved query another window changed answers `E_CONFLICT` with `details.changed`. The user
// confirms before resending without the guard; declining writes nothing.
export async function guardedSavedWrite<T>(
  write: (guarded: boolean) => Promise<T>,
): Promise<T | undefined> {
  try {
    return await write(true);
  } catch (err) {
    if (!isChangedConflict(err)) throw err;
    if (!(await confirmOverwrite(errorText(err)))) return undefined;
    return write(false);
  }
}
