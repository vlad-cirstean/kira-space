// The package's real public surface — exactly what the app and its tests use.

export { metadataValueCompletions, WELL_KNOWN_REQUEST_METADATA } from './grpc/metadata';
export {
  fromSavedGrpcRequest,
  isGrpcDirty,
  sameGrpcRequest,
  toSavedGrpcRequest,
} from './grpc/saved';
export {
  BODY_MODE_OPTIONS,
  CODE_LANGUAGE_OPTIONS,
  contentTypeCaption,
  defaultContentTypeFor,
  editorLanguageForCode,
  type HttpBodySelection,
  hasRequestBody,
  userContentTypeHeader,
} from './http/body';
export { looksLikeCurlCommand } from './http/curl/detect';
export { type CurlRequest, toCurl } from './http/curl/generate';
export { type ParsedCurl, parseCurl } from './http/curl/parse';
export { type CurlWarning, type CurlWarningKind, tokenize } from './http/curl/tokenize';
export {
  ALIAS_TO_FAKE,
  DYNAMIC_NAMES,
  type DynamicName,
  FAKE_NAMES,
  type FakeName,
  isDynamicName,
  isFakeName,
} from './http/dynamic/catalog';
export { loadDynamicGenerator } from './http/dynamic/loader';
export { goQueryEscape } from './http/escape';
export { goQueryEscapeLiteral } from './http/escapeLiteral';
export {
  type HeaderCompletion,
  headerValueCompletions,
  WELL_KNOWN_REQUEST_HEADERS,
} from './http/headers';
export {
  canEditAsRaw,
  generateRawRequest,
  generateRawRequestFromStored,
} from './http/raw/generate';
export { mergeRawHeaders } from './http/raw/mergeHeaders';
export { type ParsedRawRequest, parseRawRequest, type RawWarning } from './http/raw/parse';
export {
  fromSavedRequest,
  isDirty,
  sameRequest,
  toBuilderMethod,
  toSavedRequest,
} from './http/saved';
export {
  classifyReference,
  isDynamicReference,
  type ParsedReference,
  parseReference,
  type Reference,
  type ReferenceKind,
  resolve,
  type SubstitutionResult,
  sanitizeUrlSpan,
  splitTemplateSpans,
  type TemplateSpan,
} from './http/substitute';
export {
  applySecretValues,
  type ResolvedRequest,
  substituteBody,
} from './http/substituteRequest';
export {
  applyPipeline,
  isTransformName,
  TRANSFORM_NAMES,
  type TransformName,
} from './http/transforms';
export {
  buildQuery,
  httpRequestTitle,
  parseQuery,
  type QueryPair,
  reconcileParamDescriptions,
  type SplitUrl,
  splitUrl,
} from './http/url';
export type { TextRef } from './lib/textRef';
