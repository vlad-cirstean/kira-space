// Store shared by the grid header menu and preview. A rule applies immediately, outside the
// connection's draft. Rules live in TanStack Query's cache.

import type { MaskRule, MaskRuleFields } from '@shared/domain/mask';
import type { MaskRulesChangedEvent } from '@shared/protocol/events';
import { KEEP_WHILE_OPEN, queryClient } from '@workbench/state/queryClient';
import { control } from '../bridge/control';

export function maskRulesQueryKey(connectionId: string): readonly ['maskRules', string] {
  return ['maskRules', connectionId] as const;
}

export const maskRuleCountsQueryKey = ['maskRuleCounts'] as const;

export function maskRulesFor(connectionId: string): MaskRule[] {
  return queryClient.getQueryData<MaskRule[]>(maskRulesQueryKey(connectionId)) ?? [];
}

export async function loadMaskRules(connectionId: string): Promise<MaskRule[]> {
  const rules = await control.maskRulesList(connectionId);
  queryClient.setQueryData(maskRulesQueryKey(connectionId), rules);
  // Written in the same step as the full list, not refetched: DataToolbar.vue's `hasMaskRules` must
  // show the toggle the tick `setMaskPreview(tabId, true)` runs.
  queryClient.setQueryData<Record<string, number>>(maskRuleCountsQueryKey, (old) => ({
    ...old,
    [connectionId]: rules.length,
  }));
  return rules;
}

// upsert/remove re-call loadMaskRules synchronously: callers read rules right after, and
// `invalidateQueries` refetches only an active observer.
export async function upsertMaskRule(
  connectionId: string,
  fields: MaskRuleFields,
): Promise<MaskRule> {
  const rule = await control.maskRulesUpsert(connectionId, fields);
  await loadMaskRules(connectionId);
  // A rule can start or stop correlating, but the cached key stays valid (only regenerate
  // invalidates keys), so leave it.
  return rule;
}

export async function removeMaskRule(connectionId: string, id: string): Promise<void> {
  await control.maskRulesDelete(id);
  await loadMaskRules(connectionId);
}

export async function regenerateMaskKey(connectionId: string): Promise<void> {
  await control.maskRulesRegenerateKey(connectionId);
  // Force the next correlationKeyFor to refetch: every existing tag is stale.
  invalidateCorrelationKey(connectionId);
  // The masking preview watches this query's data identity; a shallow copy re-runs it so no tag
  // computed under the old key survives.
  const rules = queryClient.getQueryData<MaskRule[]>(maskRulesQueryKey(connectionId));
  if (rules) queryClient.setQueryData(maskRulesQueryKey(connectionId), [...rules]);
}

// A plain memoised cache, not TanStack Query: only correlationKeyFor reads it, never reactively.
const correlationKeys: Record<string, string> = {};
// Bumped on every key rotation: a fetch that started before one must not write its stale key back.
const keyGeneration: Record<string, number> = {};

function invalidateCorrelationKey(connectionId: string): void {
  keyGeneration[connectionId] = (keyGeneration[connectionId] ?? 0) + 1;
  delete correlationKeys[connectionId];
}

function hexToBytes(hex: string): Uint8Array {
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return bytes;
}

/**
 * Resolves connectionId's correlation key, caching on first use. `null` means no key needed, not
 * loading; the preview then degrades to no tag.
 */
export async function correlationKeyFor(connectionId: string): Promise<Uint8Array | null> {
  let hex = correlationKeys[connectionId];
  if (hex === undefined) {
    const generation = keyGeneration[connectionId] ?? 0;
    hex = await control.maskRulesCorrelationKey(connectionId);
    if ((keyGeneration[connectionId] ?? 0) === generation) correlationKeys[connectionId] = hex;
  }
  return hex ? hexToBytes(hex) : null;
}

/**
 * Settings glance backend: every connection id with a rule mapped to its rule count, in one batch
 * call.
 */
export async function loadMaskRuleCounts(): Promise<Record<string, number>> {
  const counts = await control.maskRulesCounts();
  queryClient.setQueryData(maskRuleCountsQueryKey, counts);
  return counts;
}

// The push already carries the fresh rule list, so write it straight into the cache; no
// writeGeneration guard, as no local draft races.
function applyRemote(event: MaskRulesChangedEvent): void {
  queryClient.setQueryData(maskRulesQueryKey(event.connectionId), event.rules);
  queryClient.setQueryData<Record<string, number>>(maskRuleCountsQueryKey, (old) => ({
    ...old,
    [event.connectionId]: event.rules.length,
  }));
  // A key rotation elsewhere stales this window's cached key: drop it so the next correlationKeyFor
  // refetches.
  if (event.keyRegenerated) invalidateCorrelationKey(event.connectionId);
}

let unsubscribeChanged: (() => void) | null = null;
let unsubscribeConnectionsChanged: (() => void) | null = null;

/**
 * Live before any Privacy tab, header menu or grid preview mounts, or another window's rule change
 * leaves this cache stale.
 */
export function initMaskRulesSync(): void {
  // One entry per connection plus one counts map; the connectionsChanged listener removes a deleted
  // connection's entry, so this stays bounded.
  queryClient.setQueryDefaults(['maskRules'], { gcTime: KEEP_WHILE_OPEN });
  queryClient.setQueryDefaults(maskRuleCountsQueryKey, { gcTime: KEEP_WHILE_OPEN });
  unsubscribeChanged?.();
  unsubscribeChanged = control.onMaskRulesChanged(applyRemote);

  // A deleted connection keeps no rules, counts or key.
  unsubscribeConnectionsChanged?.();
  unsubscribeConnectionsChanged = control.onConnectionsChanged((records) => {
    const liveIds = new Set(records.map((r) => r.id));
    for (const id of Object.keys(correlationKeys)) {
      if (!liveIds.has(id)) invalidateCorrelationKey(id);
    }
    for (const query of queryClient.getQueryCache().findAll({ queryKey: ['maskRules'] })) {
      if (!liveIds.has(query.queryKey[1] as string))
        queryClient.removeQueries({ queryKey: query.queryKey });
    }
    queryClient.setQueryData<Record<string, number>>(maskRuleCountsQueryKey, (old) => {
      if (!old) return old;
      return Object.fromEntries(Object.entries(old).filter(([id]) => liveIds.has(id)));
    });
  });
}
