import type { HeaderCompletion } from '../http/headers';

function metadataKey(label: string, detail: string): HeaderCompletion {
  // icon: 'symbol-field' matches WELL_KNOWN_REQUEST_HEADERS' own choice — a metadata key is the
  // same "field" shape a column-name completion already draws this icon for.
  return { label, detail, icon: 'symbol-field' };
}

/**
 * gRPC request metadata keys a person types: not a re-export of WELL_KNOWN_REQUEST_HEADERS, since
 * gRPC keys are lowercase by wire rule (MetadataTable.vue's placeholder says so) and the
 * vocabularies barely overlap. Excludes the HTTP/2 pseudo-headers (`:authority`, `:path`,
 * `:method`, `:scheme`), `te` and `content-type` (the client sets them), and trailer-only
 * `grpc-status`/`grpc-message`: the same request-table-only rule WELL_KNOWN_REQUEST_HEADERS states
 * for `Set-Cookie`.
 */
export const WELL_KNOWN_REQUEST_METADATA: readonly HeaderCompletion[] = [
  // auth
  metadataKey('authorization', 'auth'),
  metadataKey('x-api-key', 'auth'),
  metadataKey('cookie', 'auth'),

  // call
  metadataKey('grpc-timeout', 'call'),
  metadataKey('grpc-encoding', 'call'),
  metadataKey('grpc-accept-encoding', 'call'),
  metadataKey('grpc-message-type', 'call'),

  // tracing
  metadataKey('x-request-id', 'tracing'),
  metadataKey('traceparent', 'tracing'),
  metadataKey('tracestate', 'tracing'),
  metadataKey('user-agent', 'tracing'),
] as const;

function value(label: string): HeaderCompletion {
  return { label, icon: 'symbol-value' };
}

function prefix(label: string): HeaderCompletion {
  return { label, insert: label, icon: 'symbol-value' };
}

/**
 * The value vocabulary for the two metadata keys that have one, beside `headerValueCompletions`
 * (gRPC metadata keys are lowercase by wire rule, so the HTTP vocabulary does not apply). A prefix
 * (`Bearer `) leaves the caret after the space for a `{{variable}}`.
 */
export function metadataValueCompletions(name: string): readonly HeaderCompletion[] {
  switch (name.trim().toLowerCase()) {
    case 'authorization':
      return [
        prefix('Bearer '),
        prefix('Basic '),
        prefix('Digest '),
        prefix('Token '),
        prefix('ApiKey '),
      ];
    case 'grpc-accept-encoding':
      return [value('identity'), value('gzip')];
    default:
      return [];
  }
}
