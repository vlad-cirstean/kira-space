import type { Reference } from '@kira/api-core';
import type { GrpcMetaPairWire, GrpcRequestTabState } from '@shared/domain/grpc';
import { createSubstituter, resolvePairs } from '../shared/request/resolve';

// {{name}} substitution reuses @kira/api-core resolve() over target, metadata, message; not
// picker-supplied local paths. mergedValuesAndSecrets/collectionIdFor come from http/state because
// biome.json bars views/grpcrequest/** importing views/httprequest/**.

export interface ResolvedGrpcRequest {
  target: string;
  metadata: GrpcMetaPairWire[];
  message: string;
  refs: Reference[];
}

/**
 * Resolves non-secret {{name}} (and {{$dynamic}} given `dynamic`); a secret stays verbatim,
 * `deferred`. Only enabled, named metadata rows cross the wire.
 */
export function resolveGrpcTabState(
  state: Pick<GrpcRequestTabState, 'target' | 'metadata' | 'message'>,
  values: Readonly<Record<string, string>>,
  secretNames: readonly string[],
  dynamic?: (name: string) => string | null,
): ResolvedGrpcRequest {
  const { sub, refs } = createSubstituter(values, secretNames, dynamic);

  const target = sub(state.target);
  const metadata = resolvePairs(state.metadata, sub);
  const message = sub(state.message);

  return { target, metadata, message, refs };
}
