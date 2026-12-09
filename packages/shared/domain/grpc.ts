import { type MessageKey, t } from '@theme/i18n';
import { z } from 'zod';
import { BINDING_OFF, bindingSchema } from './environments';

/** One gRPC metadata pair; keys arrive lowercased. */
export interface GrpcMetaPairWire {
  name: string;
  value: string;
}

export interface GrpcMethodWire {
  name: string;
  fullName: string;
  clientStreaming: boolean;
  serverStreaming: boolean;
  inputType: string;
  outputType: string;
  /** The empty-instance JSON of the input message, which seeds the message editor. */
  requestTemplate: string;
}

export interface GrpcServiceWire {
  /** Short name, for display. */
  name: string;
  /** Package-qualified name; what a Call addresses. */
  fullName: string;
  methods: GrpcMethodWire[];
}

/** internal/grpcclient.Schema — GrpcService.Describe's whole answer. */
export interface GrpcSchemaWire {
  services: GrpcServiceWire[];
  mode: string;
  warnings: string[];
}

export interface GrpcMessageWire {
  seq: number;
  json: string;
  wireBytes: number;
  offsetMs: number;
}

/**
 * A non-OK gRPC status lives here, not in a thrown error; `messages` holds one for unary, N for
 * streaming.
 */
export interface GrpcCallResultWire {
  code: number;
  codeName: string;
  statusMessage: string;
  elapsedMs: number;
  header: GrpcMetaPairWire[];
  trailer: GrpcMetaPairWire[];
  messageCount: number;
  messageBytes: number;
  messages?: GrpcMessageWire[];
}

/**
 * One batch of streamed messages; `seq` is the first message's index. `done`/`status` mark the
 * terminal event.
 */
export interface GrpcCallEvent {
  callId: string;
  seq: number;
  messages: GrpcMessageWire[];
  done: boolean;
  status?: GrpcCallResultWire;
  /** Set only when the call ended other than by a clean stream end, such as Stop. */
  error?: { code: string; message: string };
}

export const GRPC_CODE_NAMES: Readonly<Record<number, string>> = {
  0: 'OK',
  1: 'Canceled',
  2: 'Unknown',
  3: 'InvalidArgument',
  4: 'DeadlineExceeded',
  5: 'NotFound',
  6: 'AlreadyExists',
  7: 'PermissionDenied',
  8: 'ResourceExhausted',
  9: 'FailedPrecondition',
  10: 'Aborted',
  11: 'OutOfRange',
  12: 'Unimplemented',
  13: 'Internal',
  14: 'Unavailable',
  15: 'DataLoss',
  16: 'Unauthenticated',
};

/**
 * Status chip colour: OK 'ok', a few retry codes 'warn', the rest 'error'; mirrors statusClass in
 * domain/http.ts.
 */
export function grpcCodeClass(code: number): 'info' | 'ok' | 'warn' | 'error' {
  if (code === 0) return 'ok';
  if (code === 4 || code === 8 || code === 14) return 'warn'; // DeadlineExceeded/ResourceExhausted/Unavailable
  return 'error';
}

export const GRPC_CODE_HINT_KEYS: Readonly<Record<number, MessageKey>> = {
  0: 'shared.grpc.codeHint.code0.tooltip',
  1: 'shared.grpc.codeHint.code1.tooltip',
  2: 'shared.grpc.codeHint.code2.tooltip',
  3: 'shared.grpc.codeHint.code3.tooltip',
  4: 'shared.grpc.codeHint.code4.tooltip',
  5: 'shared.grpc.codeHint.code5.tooltip',
  6: 'shared.grpc.codeHint.code6.tooltip',
  7: 'shared.grpc.codeHint.code7.tooltip',
  8: 'shared.grpc.codeHint.code8.tooltip',
  9: 'shared.grpc.codeHint.code9.tooltip',
  10: 'shared.grpc.codeHint.code10.tooltip',
  11: 'shared.grpc.codeHint.code11.tooltip',
  12: 'shared.grpc.codeHint.code12.tooltip',
  13: 'shared.grpc.codeHint.code13.tooltip',
  14: 'shared.grpc.codeHint.code14.tooltip',
  15: 'shared.grpc.codeHint.code15.tooltip',
  16: 'shared.grpc.codeHint.code16.tooltip',
};

/** A per-code sentence, generic for a code outside the table. */
export function grpcCodeHint(code: number): string {
  return t(GRPC_CODE_HINT_KEYS[code] ?? 'shared.grpc.codeHint.unknown.tooltip');
}

/**
 * Same fields and enabled-is-builder-only rule as httpHeaderSchema; separate type since gRPC
 * lowercases keys.
 */
export const grpcMetadataSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  enabled: z.boolean().default(true),
  description: z.string().default(''),
});
export type GrpcMetadataState = z.infer<typeof grpcMetadataSchema>;

export const grpcTlsModeSchema = /*#__PURE__*/ z.enum(['plaintext', 'tls']);
export type GrpcTlsMode = z.infer<typeof grpcTlsModeSchema>;

export const grpcDescriptorModeSchema = /*#__PURE__*/ z.enum(['reflection', 'proto']);
export type GrpcDescriptorMode = z.infer<typeof grpcDescriptorModeSchema>;

export const grpcRequestPaneSchema = /*#__PURE__*/ z.enum(['message', 'metadata', 'schema']);
export type GrpcRequestPane = z.infer<typeof grpcRequestPaneSchema>;

export const grpcResponsePaneSchema = /*#__PURE__*/ z.enum(['messages', 'metadata', 'history']);
export type GrpcResponsePane = z.infer<typeof grpcResponsePaneSchema>;

export const grpcRequestTabStateSchema = /*#__PURE__*/ z.object({
  target: z.string().default(''),
  tlsMode: grpcTlsModeSchema.default('tls'),
  caFile: z.string().default(''), // a path, never bytes
  serverName: z.string().default(''),
  descriptorMode: grpcDescriptorModeSchema.default('reflection'),
  protoPath: z.string().default(''),
  importPaths: /*#__PURE__*/ z.array(z.string()).default([]),
  service: z.string().default(''), // fully-qualified
  method: z.string().default(''),
  message: z.string().default(''),
  metadata: /*#__PURE__*/ z.array(grpcMetadataSchema).default([]),
  itemId: z.string().nullable().default(null),
  name: z.string().default(''),
  // Environment a scratch tab reads; a saved request reads its collection's binding.
  environment: bindingSchema,
  requestPane: grpcRequestPaneSchema.default('message'),
  responsePane: grpcResponsePaneSchema.default('messages'),
  requestPaneHeight: z.number().int().min(0).default(0),
  fieldDescriptions: z.boolean().default(false),
});
export type GrpcRequestTabState = z.infer<typeof grpcRequestTabStateSchema>;

export function defaultGrpcRequestTabState(): GrpcRequestTabState {
  return grpcRequestTabStateSchema.parse({ environment: BINDING_OFF });
}

/** The saved name, else Service/Method, else the target, else 'New gRPC request'. */
export function grpcRequestTitle(state: {
  name: string;
  service: string;
  method: string;
  target: string;
}): string {
  if (state.name) return state.name;
  if (state.service && state.method) return `${state.service}/${state.method}`;
  if (state.target) return state.target;
  return t('shared.grpc.newRequest.title');
}

/** Mirrors grpc_call_history.streaming. */
export const GRPC_STREAMING_KINDS = ['unary', 'server'] as const;
export type GrpcStreamingKind = (typeof GRPC_STREAMING_KINDS)[number];

export function grpcStreamingLabel(kind: GrpcStreamingKind): string {
  return kind === 'server'
    ? t('shared.grpc.streaming.stream.label')
    : t('shared.grpc.streaming.unary.label');
}
