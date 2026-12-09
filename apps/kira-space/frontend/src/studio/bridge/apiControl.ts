import * as ApiConfigService from '@bindings/apiconfigservice.js';
import * as CollectionsService from '@bindings/collectionsservice.js';
import * as EnvironmentsService from '@bindings/environmentsservice.js';
import * as GrpcHistoryService from '@bindings/grpchistoryservice.js';
import * as GrpcService from '@bindings/grpcservice.js';
import * as HttpService from '@bindings/httpservice.js';
import type * as WailsModels from '@bindings/models.js';
import * as ResponseHistoryService from '@bindings/responsehistoryservice.js';
import * as VariablesEditService from '@bindings/variableseditservice.js';
import * as VariablesService from '@bindings/variablesservice.js';
// model.SavedRequest is a storage type: renderer types against it through vite's @bindings-internal
// alias.
import type * as WailsStorageModels from '@bindings-internal/storage/model/models.js';
import type {
  ApiAgentEnvironment,
  ApiConfigView,
  ApiFileDetail,
  ApiFormResult,
  ApiSecretOwner,
  ApiUnlockResult,
  ApiVariableEdit,
} from '@shared/domain/apiConfig';
import type { ImportResult } from '@shared/domain/collections';
import type { PaletteColor } from '@shared/domain/color';
import type { EffectiveVariable, Environment } from '@shared/domain/environments';
import type {
  GrpcCallEvent,
  GrpcCallResultWire,
  GrpcMetaPairWire,
  GrpcSchemaWire,
} from '@shared/domain/grpc';
import type { GrpcCallHistoryEntry, GrpcCallSnapshot } from '@shared/domain/grpcHistory';
import type {
  HttpBodyWire,
  HttpHeaderWire,
  HttpRequestSettingsWire,
  HttpResponseWire,
} from '@shared/domain/http';
import type { ResponseHistoryEntry, ResponseHistorySnapshot } from '@shared/domain/responseHistory';
import type {
  ApiVariable,
  ApiVariableHistoryEntry,
  RevealResult,
  VariableScope,
} from '@shared/domain/variables';
import type { ApiDataChangedEvent } from '@shared/protocol/events';
import { CHANNEL } from '@shared/protocol/events';
import { on, trust, unwrap, windowKey } from '@workbench/bridge/rpc';
import type { FormEdit } from '@workbench/config/configForm';

// The Api module's binding surface; bridge/index.ts composes it into `control`, this file never
// imports control.ts.

// model.VariableScope is a Go named string, so the generator emits a TS `enum`; a plain literal is
// not assignable.
function scopeArg(scope: VariableScope): WailsStorageModels.VariableScope {
  return scope as unknown as WailsStorageModels.VariableScope;
}

export const apiControl = {
  // Via the op scheduler, never the webview's fetch (docs/architecture/overview.md "Go owns the
  // network").
  // Closing a window aborts the request: Wails passes the ctx the TS signature drops. Both scope
  // ids '' is valid; itemId and incognito are optional.
  httpSend: (args: {
    opId: string;
    tabId: string;
    method: string;
    url: string;
    headers: HttpHeaderWire[];
    body: HttpBodyWire;
    collectionId: string;
    environmentId: string;
    itemId?: string;
    incognito?: boolean;
    options?: HttpRequestSettingsWire;
  }): Promise<HttpResponseWire> =>
    unwrap(
      HttpService.Send({
        ...args,
        itemId: args.itemId ?? '',
        incognito: args.incognito ?? false,
        options: args.options ?? {},
      }),
    ).then((r) => trust<HttpResponseWire>(r)),

  // No op scheduler, so no opId/tabId.
  httpClearCookies: (): Promise<void> => unwrap(HttpService.ClearCookies()),

  // Resolves a target's services and methods; the reflection cache lives in Go, `reload` bypasses
  // it.
  grpcDescribe: (args: {
    descriptorMode: 'reflection' | 'proto';
    target: string;
    tls: { enabled: boolean; caFile: string; serverName: string };
    metadata: GrpcMetaPairWire[];
    protoPath: string;
    importPaths: string[];
    collectionId: string;
    environmentId: string;
    reload: boolean;
    /** Names the describe as a cancellable op (`opsCancel`); never persisted. */
    opId: string;
  }): Promise<GrpcSchemaWire> =>
    unwrap(GrpcService.Describe(args)).then((r) => trust<GrpcSchemaWire>(r)),

  // Runs through the op scheduler like HttpService.Send. `streaming` tells Go to run Unary or
  // ServerStream, from the resolved schema.
  grpcCall: (args: {
    opId: string;
    tabId: string;
    streaming: boolean;
    descriptorMode: 'reflection' | 'proto';
    target: string;
    tls: { enabled: boolean; caFile: string; serverName: string };
    protoPath: string;
    importPaths: string[];
    service: string;
    method: string;
    messageJson: string;
    metadata: GrpcMetaPairWire[];
    collectionId: string;
    environmentId: string;
    itemId?: string;
    incognito?: boolean;
  }): Promise<GrpcCallResultWire> =>
    unwrap(
      GrpcService.Call({
        ...args,
        windowKey,
        itemId: args.itemId ?? '',
        incognito: args.incognito ?? false,
      }),
    ).then((r) => trust<GrpcCallResultWire>(r)),

  // One server-streaming call's coalesced message batches, emitted to this window only.
  onGrpcCall: (cb: (event: GrpcCallEvent) => void): (() => void) => on(CHANNEL.grpcCall, cb),

  // Every API-client mutation broadcasts the scopes it touched; apiQueries.ts is the one
  // subscriber.
  onApiDataChanged: (cb: (event: ApiDataChangedEvent) => void): (() => void) =>
    on(CHANNEL.apiDataChanged, cb),
  // Environment files and their variables broadcast on their own channel, same payload.
  onEnvironmentsChanged: (cb: (event: ApiDataChangedEvent) => void): (() => void) =>
    on(CHANNEL.environmentsChanged, cb),

  // Wrappers typed against generated models, not `trust<T>()`: a saved request is trusted only as
  // tab state. Import/export cross as paths, never bytes.
  collectionsList: (): Promise<{
    collections: WailsModels.CollectionSummary[];
    items: WailsModels.ItemSummary[];
  }> =>
    // Explicit type argument as in `connectionsTest`: tests/unit's tsconfig resolves
    // $CancellablePromise loosely, so `.then` needs the awaited type.
    unwrap<WailsModels.CollectionsTree>(CollectionsService.List()).then((r) => ({
      collections: r.collections ?? [],
      items: r.items ?? [],
    })),
  collectionsGetRequest: (itemId: string): Promise<WailsStorageModels.SavedRequest> =>
    unwrap(CollectionsService.GetRequest({ itemId })),
  /**
   * `expect`/`expectName` are the request and item name this window last read; a stored item
   * differing in either answers `E_CONFLICT` with `details.changed`.
   */
  collectionsSaveRequest: (
    itemId: string,
    name: string,
    request: WailsStorageModels.SavedRequest,
    expect?: { request: WailsStorageModels.SavedRequest; name: string },
  ): Promise<WailsModels.ItemSummary> =>
    unwrap(
      CollectionsService.SaveRequest({
        itemId,
        name,
        request,
        expect: expect?.request ?? null,
        expectName: expect?.name ?? null,
      }),
    ),
  // GetRequest/SaveRequest's own gRPC siblings.
  collectionsGetGrpcRequest: (itemId: string): Promise<WailsStorageModels.SavedGrpcRequest> =>
    unwrap(CollectionsService.GetGrpcRequest({ itemId })),
  collectionsSaveGrpcRequest: (
    itemId: string,
    name: string,
    request: WailsStorageModels.SavedGrpcRequest,
    expect?: { request: WailsStorageModels.SavedGrpcRequest; name: string },
  ): Promise<WailsModels.ItemSummary> =>
    unwrap(
      CollectionsService.SaveGrpcRequest({
        itemId,
        name,
        request,
        expect: expect?.request ?? null,
        expectName: expect?.name ?? null,
      }),
    ),
  collectionsCreateCollection: (name: string): Promise<WailsModels.CollectionSummary> =>
    unwrap(CollectionsService.CreateCollection({ name })),
  collectionsCreateItem: (args: {
    collectionId: string;
    parentId: string | null;
    kind: 'folder' | 'request';
    request?: WailsStorageModels.SavedRequest | null;
    name: string;
  }): Promise<WailsModels.ItemSummary> =>
    unwrap(CollectionsService.CreateItem({ ...args, request: args.request ?? null })),
  // gRPC sibling of CreateItem: always a request, never a folder.
  collectionsCreateGrpcItem: (args: {
    collectionId: string;
    parentId: string | null;
    request?: WailsStorageModels.SavedGrpcRequest | null;
    name: string;
  }): Promise<WailsModels.ItemSummary> =>
    unwrap(CollectionsService.CreateGrpcItem({ ...args, request: args.request ?? null })),
  collectionsRename: (id: string, target: 'collection' | 'item', name: string): Promise<void> =>
    unwrap(CollectionsService.Rename({ id, target, name })),
  collectionsDeleteMany: (args: { collectionIds: string[]; itemIds: string[] }): Promise<void> =>
    unwrap(CollectionsService.DeleteMany(args)),
  /** Answers each moved row id with its new id: a move into another file makes new rows. */
  collectionsMoveItems: (args: {
    itemIds: string[];
    collectionId: string;
    parentId: string | null;
    beforeId: string | null;
  }): Promise<Record<string, string>> =>
    unwrap(CollectionsService.MoveItems(args)).then((r) => trust<Record<string, string>>(r ?? {})),
  /** Puts the listed collections first, in order. */
  collectionsReorderCollections: (ids: string[]): Promise<void> =>
    unwrap(CollectionsService.ReorderCollections({ ids })),
  /** binding: 'off', 'active' or an environment id. */
  collectionsSetEnvironment: (collectionId: string, binding: string): Promise<void> =>
    unwrap(CollectionsService.SetEnvironment({ collectionId, binding })),
  collectionsImport: (paths: string[]): Promise<ImportResult> =>
    unwrap(CollectionsService.Import({ paths })).then((r) => trust<ImportResult>(r)),
  // ExportReport.secretCount lets the panel say "N secret values were not written" once.
  collectionsExport: (collectionId: string, path: string): Promise<WailsModels.ExportReport> =>
    unwrap(CollectionsService.Export({ collectionId, path })),

  // Config file status and secret names; SetSecret is write-only, no call returns a value.
  apiConfigView: (): Promise<ApiConfigView> =>
    unwrap(ApiConfigService.View()).then((r) => trust<ApiConfigView>(r)),
  // owner: whose namespace holds the secret, 'api' (collections) or 'environments'.
  apiConfigSetSecret: (
    owner: ApiSecretOwner,
    name: string,
    value: string,
  ): Promise<ApiConfigView> =>
    unwrap(ApiConfigService.SetSecret({ owner, name, value })).then((r) => trust<ApiConfigView>(r)),
  apiConfigDeleteSecret: (owner: ApiSecretOwner, name: string): Promise<ApiConfigView> =>
    unwrap(ApiConfigService.DeleteSecret({ owner, name })).then((r) => trust<ApiConfigView>(r)),
  apiConfigAgentAccess: (): Promise<ApiAgentEnvironment[]> =>
    unwrap(EnvironmentsService.AgentAccess()).then((r) => trust<ApiAgentEnvironment[]>(r ?? [])),
  // One batch of variable edits across the named files; a secret value is sealed in the same call.
  apiConfigEditVariables: (edits: ApiVariableEdit[]): Promise<ApiConfigView> =>
    unwrap(VariablesEditService.Edit({ edits })).then((r) => trust<ApiConfigView>(r)),
  // Unlock reveals values, so it is gated like every reveal; never rejects on a refusal.
  apiConfigUnlockVariables: (
    edits: ApiVariableEdit[],
    confirmed: boolean,
  ): Promise<ApiUnlockResult> =>
    unwrap(VariablesEditService.Unlock({ edits, confirmed })).then((r) =>
      trust<ApiUnlockResult>(r),
    ),
  apiConfigFile: (file: string): Promise<ApiFileDetail> =>
    unwrap(ApiConfigService.File({ file })).then((r) => trust<ApiFileDetail>(r)),
  apiConfigSaveFile: (file: string, text: string, baseHash: string): Promise<ApiFileDetail> =>
    unwrap(ApiConfigService.SaveFile({ file, text, baseHash })).then((r) =>
      trust<ApiFileDetail>(r),
    ),
  apiConfigForm: (file: string, text: string, edits: FormEdit[]): Promise<ApiFormResult> =>
    unwrap(
      ApiConfigService.Form({
        file,
        text,
        edits: edits.map((e) => ({ path: e.path, value: e.value ?? null, unset: e.unset })),
      }),
    ).then((r) => trust<ApiFormResult>(r)),

  // Wrappers typed against the shared domain mirrors, not generated models: nothing here becomes
  // tab state.
  variablesListEnvironments: (): Promise<Environment[]> =>
    unwrap(EnvironmentsService.List()).then((r) => trust<Environment[]>(r ?? [])),
  variablesCreateEnvironment: (
    name: string,
    description = '',
    color: PaletteColor = 'none',
  ): Promise<Environment> =>
    unwrap(EnvironmentsService.Create({ name, description, color })).then((r) =>
      trust<Environment>(r),
    ),
  variablesDeleteEnvironment: (id: string): Promise<void> =>
    unwrap(EnvironmentsService.Delete({ id })),
  variablesReorderEnvironments: (ids: string[]): Promise<void> =>
    unwrap(EnvironmentsService.Reorder({ ids })),
  variablesDuplicateEnvironment: (id: string): Promise<Environment> =>
    unwrap(EnvironmentsService.Duplicate({ id })).then((r) => trust<Environment>(r)),
  // id: '' selects "No environment".
  variablesSetActiveEnvironment: (id: string): Promise<void> =>
    unwrap(EnvironmentsService.SetActive({ id })),
  /** What a send in the collection reads when `environmentId` is the caller's active one. */
  environmentsEffective: (
    collectionId: string,
    environmentId: string,
  ): Promise<EffectiveVariable[]> =>
    unwrap(EnvironmentsService.Effective({ collectionId, environmentId })).then((r) =>
      trust<EffectiveVariable[]>(r ?? []),
    ),
  variablesList: (scope: VariableScope, ownerId: string): Promise<ApiVariable[]> =>
    unwrap(VariablesService.List({ scope: scopeArg(scope), ownerId })).then((r) =>
      trust<ApiVariable[]>(r ?? []),
    ),
  variablesHistory: (variableId: string): Promise<ApiVariableHistoryEntry[]> =>
    unwrap(VariablesService.History({ variableId })).then((r) =>
      trust<ApiVariableHistoryEntry[]>(r ?? []),
    ),

  // Neither reveal call rejects: the outcome says what happened (revealed | cancelled |
  // confirmation-required | error), as connectionsReveal does.
  variablesReveal: (variableId: string, confirmed: boolean): Promise<RevealResult> =>
    unwrap(VariablesService.Reveal({ variableId, confirmed })).then((r) => trust<RevealResult>(r)),
  variablesRevealHistory: (historyId: string, confirmed: boolean): Promise<RevealResult> =>
    unwrap(VariablesService.RevealHistory({ historyId, confirmed })).then((r) =>
      trust<RevealResult>(r),
    ),

  // Five wrappers over ResponseHistoryService. List/Clear take both ids ('' for the one not
  // applying); the service computes the scope key.
  historyList: (itemId: string, tabId: string): Promise<ResponseHistoryEntry[]> =>
    unwrap(ResponseHistoryService.List({ itemId, tabId })).then((r) =>
      trust<ResponseHistoryEntry[]>(r ?? []),
    ),
  historyGet: (id: string): Promise<ResponseHistorySnapshot> =>
    unwrap(ResponseHistoryService.Get({ id })).then((r) => trust<ResponseHistorySnapshot>(r)),
  historyDelete: (id: string): Promise<void> => unwrap(ResponseHistoryService.Delete({ id })),
  historyClear: (itemId: string, tabId: string): Promise<void> =>
    unwrap(ResponseHistoryService.Clear({ itemId, tabId })),
  // Called from the Save-as path right after the CreateItem that produced itemId.
  historyAdopt: (tabId: string, itemId: string): Promise<number> =>
    // Explicit type argument, as in collectionsList above: `.then` needs the awaited type named.
    unwrap<WailsModels.ResponseHistoryAdoptResult>(
      ResponseHistoryService.Adopt({ tabId, itemId }),
    ).then((r) => r.adopted),

  // GrpcHistoryService's five wrappers: same shape as ResponseHistoryService, for the gRPC history
  // table.
  grpcHistoryList: (itemId: string, tabId: string): Promise<GrpcCallHistoryEntry[]> =>
    unwrap(GrpcHistoryService.List({ itemId, tabId })).then((r) =>
      trust<GrpcCallHistoryEntry[]>(r ?? []),
    ),
  grpcHistoryGet: (id: string): Promise<GrpcCallSnapshot> =>
    unwrap(GrpcHistoryService.Get({ id })).then((r) => trust<GrpcCallSnapshot>(r)),
  grpcHistoryDelete: (id: string): Promise<void> => unwrap(GrpcHistoryService.Delete({ id })),
  grpcHistoryClear: (itemId: string, tabId: string): Promise<void> =>
    unwrap(GrpcHistoryService.Clear({ itemId, tabId })),
  grpcHistoryAdopt: (tabId: string, itemId: string): Promise<number> =>
    unwrap<WailsModels.GrpcHistoryAdoptResult>(GrpcHistoryService.Adopt({ tabId, itemId })).then(
      (r) => r.adopted,
    ),
};
