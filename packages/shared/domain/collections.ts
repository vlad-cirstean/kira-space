import { z } from 'zod';
import { grpcDescriptorModeSchema, grpcMetadataSchema, grpcTlsModeSchema } from './grpc';
import {
  httpBinaryFileSchema,
  httpBodyModeSchema,
  httpCodeLanguageSchema,
  httpFormDataFieldSchema,
  httpHeaderSchema,
  httpUrlEncodedFieldSchema,
} from './http';

// The TypeScript mirror of Go's model.SavedRequest: the request half of httpRequestTabStateSchema, field for field, and nothing else.
// Not the tab state: the four UI-only fields (requestPane, responsePane, responseView, requestPaneHeight) stay out, or scrolling a pane would mark a saved request dirty.
// Not the wire body: httpBodyWire drops disabled rows, a saved request keeps them. Not opaque like tabs.state_json: Go writes this document on import, so Go owns the type.
// Zod-parsed at one boundary, `openCollectionRequestTab`, where the result becomes tab state (reusing TabKindDef.parseState).
// `method` is a plain string: Postman has 15 methods plus custom ones and Go stores what the file said; coercion to a displayable method happens at that boundary, since rejecting the document would drop an openable request.
export const httpSavedRequestSchema = /*#__PURE__*/ z.object({
  method: z.string().default('GET'),
  url: z.string().default(''),
  headers: /*#__PURE__*/ z.array(httpHeaderSchema).default([]),
  bodyMode: httpBodyModeSchema.default('none'),
  body: z.string().default(''),
  code: z.string().default(''),
  codeLanguage: httpCodeLanguageSchema.default('json'),
  urlEncoded: /*#__PURE__*/ z.array(httpUrlEncodedFieldSchema).default([]),
  formData: /*#__PURE__*/ z.array(httpFormDataFieldSchema).default([]),
  binaryFile: httpBinaryFileSchema,
  // The preprocess step normalizes both to `{}` before the record schema ever sees them.
  paramDescriptions: /*#__PURE__*/ z
    .preprocess((v) => v ?? {}, z.record(z.string(), z.string()))
    .default({}),
});
export type HttpSavedRequest = z.infer<typeof httpSavedRequestSchema>;

/** An empty saved request — what a brand-new collection row starts as. */
export function defaultHttpSavedRequest(): HttpSavedRequest {
  return httpSavedRequestSchema.parse({});
}

export const grpcSavedRequestSchema = /*#__PURE__*/ z.object({
  target: z.string().default(''),
  tlsMode: grpcTlsModeSchema.default('tls'),
  caFile: z.string().default(''),
  serverName: z.string().default(''),
  descriptorMode: grpcDescriptorModeSchema.default('reflection'),
  protoPath: z.string().default(''),
  importPaths: /*#__PURE__*/ z.array(z.string()).default([]),
  service: z.string().default(''),
  method: z.string().default(''),
  message: z.string().default(''),
  metadata: /*#__PURE__*/ z.array(grpcMetadataSchema).default([]),
});
export type GrpcSavedRequest = z.infer<typeof grpcSavedRequestSchema>;

/** An empty saved gRPC request — what a brand-new collection row starts as. */
export function defaultGrpcSavedRequest(): GrpcSavedRequest {
  return grpcSavedRequestSchema.parse({});
}

// The two flat row shapes CollectionsService.List answers with.
export interface CollectionSummary {
  id: string;
  name: string;
  /** The collection's config file name in the api folder. */
  file: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

/** `method` and `url` are denormalized so the tree shows a method chip and searches URLs without reading a body ('' for a folder).
 *  `protocol` ('http' -> model.SavedRequest, 'grpc' -> model.SavedGrpcRequest) says which shape `request_json` holds for a leaf; it is not a third `kind`. */
export interface CollectionItemSummary {
  id: string;
  collectionId: string;
  parentId: string | null;
  kind: CollectionItemKind;
  name: string;
  sortOrder: number;
  method: string;
  url: string;
  protocol: CollectionItemProtocol;
  createdAt: string;
  updatedAt: string;
}

export const COLLECTION_ITEM_KINDS = ['folder', 'request'] as const;
export type CollectionItemKind = (typeof COLLECTION_ITEM_KINDS)[number];

export const COLLECTION_ITEM_PROTOCOLS = ['http', 'grpc'] as const;
export type CollectionItemProtocol = (typeof COLLECTION_ITEM_PROTOCOLS)[number];

/** Which of the two tables a tree row lives in — the renderer passes this rather than knowing. */
export type CollectionTarget = 'collection' | 'item';

export interface ImportWarning {
  kind: string;
  count: number;
  detail: string;
}

/** One imported Postman environment file (CollectionsService.Import). */
export interface EnvironmentImportReport {
  environmentId: string;
  name: string;
  variables: number;
  /** Names of the secret variables that arrived with no value. */
  secretsUnset: string[];
  warnings: ImportWarning[];
}

/** One picked file's outcome: `kind` is '' (and `error` set) when the file failed. */
export interface ImportFileResult {
  path: string;
  fileName: string;
  kind: 'collection' | 'environment' | '';
  collection: ImportReport | null;
  environment: EnvironmentImportReport | null;
  error: string | null;
}

export interface ImportResult {
  files: ImportFileResult[];
}

export interface ImportReport {
  collectionId: string;
  name: string;
  folders: number;
  requests: number;
  /** Names of the secret variables that arrived with no value; a collection import seals none. */
  secretsUnset: string[];
  warnings: ImportWarning[];
}
