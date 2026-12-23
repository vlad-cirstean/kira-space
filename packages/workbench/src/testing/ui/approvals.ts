import type { ApprovalItem } from '@shared/domain/approvals';
import { CHANNEL } from '@shared/protocol/events';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { emitWailsEvent } from './mockRuntime';
import { emitPrompts, routed } from './prompts';

/** A recorded item given a live clock: it expires `seconds` from now. */
export function liveItem(item: ApprovalItem, seconds = 600, createdAt = Date.now()): ApprovalItem {
  return { ...item, createdAt, expiresAt: createdAt + seconds * 1000 };
}

/** Pushes the queue's whole list and router entries targeting the UI suite's window. */
export async function pushApprovals(page: UiPage, items: ApprovalItem[]): Promise<void> {
  await emitWailsEvent(page, CHANNEL.approvalsChanged, items);
  await emitPrompts(
    page,
    items.map((i) => routed('approval', i.id)),
  );
}

/** Launches the app and queues `item` live; returns the window. */
export async function relaunchWithApproval(
  relaunch: (options: Record<string, never>) => Promise<{ window: UiPage }>,
  item: ApprovalItem,
): Promise<UiPage> {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(item)]);
  return page;
}

/** The mock answer for an ApprovalsService.Answer call: every id accepted. */
export function answeredOk(ids: string[]): { id: string; code: string; error: string }[] {
  return ids.map((id) => ({ id, code: '', error: '' }));
}
