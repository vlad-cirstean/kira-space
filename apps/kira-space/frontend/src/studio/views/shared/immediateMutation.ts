import type { MutationRowOp } from '@shared/domain/mutations';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { data } from '../../bridge/data';
import { confirmOverwrite, isChangedConflict } from '../../state/confirmOverwrite';
import { reloadTabsForTarget } from '../../state/viewCommands';

// Body behind documents/keyvalue/stream mutations.ts: resolve the tab, one data.mutate, reload the tab's page, notify
// sibling tabs on the same target. `after` is an optional tail (deleteKey's browseInvalidate). addKey does not use
// this: it opens a new tab.
export function createImmediateMutator<
  T extends { connectionId: string | null; path: string },
>(opts: {
  findTab(tabId: string): T | null;
  reload(tabId: string): Promise<void>;
  /** Backstop behind the gated UI: refuses a write whose shown data outlived its connection. */
  isStale(tabId: string): boolean;
}): (
  tabId: string,
  ops: MutationRowOp[],
  after?: (tab: T & { connectionId: string }) => void | Promise<void>,
  /** Sent after the user confirms a conflict: the same write without its guard. `confirm` defaults
   *  to the changed-since-loaded question and `when` to a conflict flagged `details.changed`. */
  overwrite?: {
    ops: MutationRowOp[];
    confirm?: (detail: string) => Promise<boolean>;
    when?: (err: unknown) => boolean;
  },
) => Promise<boolean> {
  return async (tabId, ops, after, overwrite) => {
    const tab = opts.findTab(tabId);
    if (!tab?.connectionId) return true;
    if (opts.isStale(tabId)) throw new Error(t('studio.common.connectionLost.error'));
    const request = { tabId, connectionId: tab.connectionId, path: tab.path };
    try {
      await data.mutate({ ...request, ops });
    } catch (err) {
      if (!overwrite || !(overwrite.when ?? isChangedConflict)(err)) throw err;
      // Declined: nothing was written, so the caller keeps its edit open.
      if (!(await (overwrite.confirm ?? confirmOverwrite)(errorText(err)))) return false;
      await data.mutate({ ...request, ops: overwrite.ops });
    }
    // The write already succeeded: a failure below must not read as "mutation failed", since a retry duplicates
    // non-idempotent writes (Redis list push, stream XADD). Each step has its own try/catch; failures are reported
    // together afterward.
    const failures: string[] = [];
    try {
      await opts.reload(tabId);
    } catch (err) {
      failures.push(errorText(err));
    }
    try {
      reloadTabsForTarget(tab.connectionId, tab.path, tabId);
    } catch (err) {
      failures.push(errorText(err));
    }
    try {
      await after?.(tab as T & { connectionId: string });
    } catch (err) {
      failures.push(errorText(err));
    }
    if (failures.length > 0) {
      throw new Error(t('studio.common.refreshFailed.error', { errors: failures.join('; ') }));
    }
    return true;
  };
}
