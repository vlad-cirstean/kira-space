import type { ConnectionSummary } from '@shared/domain/connection';

// The shape these fixtures hand straight to an adapter's Connect().
// `preconnect`/`preconnectSidecar`/ `preconnectDelaySec` are omitted: they govern main's
// arm()/monitor decision, not the adapter.
export type ResolvedConnectionConfig = Omit<
  ConnectionSummary,
  'file' | 'preconnect' | 'preconnectSidecar' | 'preconnectDelaySec'
> & {
  password: string | null;
};
