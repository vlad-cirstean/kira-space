import type { Reference } from '@kira/api-core';
import type { GrpcMetaPairWire, GrpcRequestTabState } from '@shared/domain/grpc';
import { createSubstituter, resolvePairs } from '../shared/request/resolve';

// {{name}} substitution reuses @kira/api-core's two-token resolve() over gRPC's target, metadata and message. Not
// protoPath/importPaths/caFile (picker-supplied local paths). mergedValuesAndSecrets/collectionIdFor come from
// http/state/{variables,collections} because views/grpcrequest/** may not import views/httprequest/** (biome.json).

export interface ResolvedGrpcRequest {
  target: string;
  metadata: GrpcMetaPairWire[];
  message: string;
  refs: Reference[];
}

/** Resolves every non-secret {{name}} (and {{$dynamic}}, when `dynamic` is supplied)
 *  reference across target/metadata/message — a secret name is left verbatim and classified
 *  'deferred' (Go finishes it, strictly after op.SetCommand). Only enabled, named metadata rows
 *  cross the wire — mirrors buildBodyWire's own header filter (views/httprequest/state.ts). */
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
