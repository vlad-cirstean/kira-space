import type { Reference } from '@kira/api-core';
import type { GrpcMetaPairWire, GrpcRequestTabState } from '@shared/domain/grpc';
import { createSubstituter, resolvePairs } from '../shared/request/resolve';

// {{name}} substitution reuses @kira/api-core's two-token resolve() over target, metadata and message; not protoPath/importPaths/caFile (picker-supplied local paths).
// mergedValuesAndSecrets/collectionIdFor come from http/state/{variables,collections} because views/grpcrequest/** may not import views/httprequest/** (biome.json).

export interface ResolvedGrpcRequest {
  target: string;
  metadata: GrpcMetaPairWire[];
  message: string;
  refs: Reference[];
}

/** Resolves every non-secret {{name}} (and {{$dynamic}} when `dynamic` is given) across target, metadata and message; a secret name stays verbatim, classified 'deferred' (Go finishes it after op.SetCommand).
 * Only enabled, named metadata rows cross the wire, as buildBodyWire's header filter (views/httprequest/state.ts). */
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
