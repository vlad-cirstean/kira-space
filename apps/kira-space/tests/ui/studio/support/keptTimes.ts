import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem } from '@workbench/testing/ui/approvals';

interface Kept {
  kept: Record<string, unknown>[];
}

export function withTimes(it: ApprovalItem): ApprovalItem {
  const payload = structuredClone(it.payload) as Kept & { request?: Kept };
  const holder = payload.request?.kept ? payload.request : payload;
  holder.kept = holder.kept.map((k) => ({
    ...k,
    createdAt: new Date(Date.now() - 60_000).toISOString(),
    expiresAt: new Date(Date.now() + 59 * 60_000).toISOString(),
  }));
  return liveItem({ ...it, payload });
}
