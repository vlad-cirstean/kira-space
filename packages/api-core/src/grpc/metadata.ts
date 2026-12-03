import type { HeaderCompletion } from '../http/headers';

function metadataKey(label: string, detail: string): HeaderCompletion {
  // icon: 'symbol-field' matches WELL_KNOWN_REQUEST_HEADERS' own choice — a metadata key is the
  // same "field" shape a column-name completion already draws this icon for.
  return { label, detail, icon: 'symbol-field' };
}

/**
 * gRPC metadata keys a person types, lowercase by wire rule; excludes pseudo-headers, client-set
 * `te` and `content-type`, and trailer-only `grpc-status`/`grpc-message`.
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
 * Value vocabulary for the two metadata keys that have one; a prefix (`Bearer `) leaves the caret
 * after the space for a `{{variable}}`.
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
