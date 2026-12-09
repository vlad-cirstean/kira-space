import type { EffectiveVariable } from '@shared/domain/environments';
import type { ApiVariable } from '@shared/domain/variables';
import { IPC } from './ipcChannels';
import type { ControlSnapshot } from './types';

// Specs snapshot variable rows per owner; Go computes what a send reads, so the mock derives
// that answer from the same snapshots (collection defaults under the bound environment).

type Snaps = ReadonlyMap<string, ControlSnapshot[]>;

interface ListArgs {
  scope?: string;
  ownerId?: string;
}

function rowsFor(byChannel: Snaps, scope: string, ownerId: string): ApiVariable[] {
  if (ownerId === '') return [];
  const snaps = byChannel.get(IPC.variablesList) ?? [];
  const exact = snaps.find((s) => {
    const a = s.args as ListArgs | undefined;
    return a?.scope === scope && a?.ownerId === ownerId;
  });
  // A single snapshot answers every owner, as the channel lookup does.
  const snap = exact ?? (snaps.length === 1 ? snaps[0] : undefined);
  return (snap?.response as ApiVariable[] | undefined) ?? [];
}

function bindingOf(byChannel: Snaps, collectionId: string): string {
  const tree = byChannel.get(IPC.collectionsList)?.[0]?.response as
    | { collections?: { id: string; environment?: string }[] }
    | undefined;
  return tree?.collections?.find((c) => c.id === collectionId)?.environment ?? 'active';
}

function pinnedId(byChannel: Snaps, stem: string): string {
  const envs = (byChannel.get(IPC.variablesListEnvironments)?.[0]?.response ?? []) as {
    id: string;
    file: string;
  }[];
  return envs.find((e) => e.file === `${stem}.environment.yaml`)?.id ?? '';
}

function effectiveRow(v: ApiVariable, source: EffectiveVariable['source']): EffectiveVariable {
  return {
    name: v.name,
    value: v.isSecret ? '' : v.value,
    isSecret: v.isSecret,
    secretSet: v.secretSet,
    description: v.description,
    source,
  };
}

/** The JSON body of an `EnvironmentsService.Effective` call. */
export function effectiveBody(byChannel: Snaps, callArgs: unknown): string {
  const { collectionId = '', environmentId = '' } = (callArgs ?? {}) as {
    collectionId?: string;
    environmentId?: string;
  };
  let envId = environmentId;
  if (collectionId !== '') {
    const binding = bindingOf(byChannel, collectionId);
    if (binding === 'off') envId = '';
    else if (binding !== 'active') envId = pinnedId(byChannel, binding);
  }
  const merged = new Map<string, EffectiveVariable>();
  for (const v of rowsFor(byChannel, 'collection', collectionId)) {
    if (!merged.has(v.name)) merged.set(v.name, effectiveRow(v, 'collection'));
  }
  const seen = new Set<string>();
  for (const v of rowsFor(byChannel, 'environment', envId)) {
    if (seen.has(v.name)) continue;
    seen.add(v.name);
    merged.set(v.name, effectiveRow(v, 'environment'));
  }
  return JSON.stringify([...merged.values()]);
}
