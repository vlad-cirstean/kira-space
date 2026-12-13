import { errorText } from '@workbench/bridge/codedError';
import { control } from '../../../bridge/control';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useLaunchOpener } from './useLaunchOpener';

/** Answers the server, which waits for the terminal before it tells the phone. */
export function installWindowLaunch(): () => void {
  return control.onWindowOpenLaunch(async (event) => {
    let failure = '';
    try {
      await useLaunchOpener().open(event.launch);
      if (!event.background) {
        useAdeBoardUiStore().openSession({
          taskId: event.taskId,
          branchId: event.branchId,
          sessionId: event.launch.sessionId,
        });
      }
    } catch (err) {
      failure = errorText(err);
    }
    await control.mobileLaunchOpened(event.launch.terminalId, failure).catch(() => {
      // The phone gives up waiting on its own when this answer cannot be delivered.
    });
  });
}
