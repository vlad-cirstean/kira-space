# P805 ledger, stream D

Kept comment groups over 2 lines. One entry per group.

- apps/kira-space/frontend/src/studio/views/grid/menu.ts:113 (3 lines): multi-step invariant, setFilter must resolve before the focus request or the mount-load consumes it
- apps/kira-space/frontend/src/studio/views/shared/document/ejson.ts:2 (3 lines): file doc with wire format, EJSON v2 wrapper recognition by shape and numeric string wrappers
- apps/kira-space/frontend/src/studio/views/shared/document/rows.ts:1 (3 lines): file doc, why plain Maps/Sets with one reactive surface (frame budget)
- apps/kira-space/frontend/src/studio/views/shared/page/columns.ts:153 (3 lines): multi-step invariant, runway constants and their zero-velocity identity
- apps/kira-space/frontend/src/studio/views/shared/slick/dataSource.ts:3 (3 lines): file doc, seam over the frozen-page pipeline and who re-exports it
- apps/kira-space/frontend/src/studio/views/shared/slick/kiraSlickGrid.ts:97 (9 lines): upstream-coupling re-check list for a slickgrid bump, class doc
- apps/kira-space/frontend/src/studio/views/shared/slick/kiraSlickGrid.ts:152 (4 lines): multi-step invariant, catch-up render termination and two-part quiescence gate
- apps/kira-space/frontend/src/studio/views/shared/slick/scrollTrace.ts:1 (5 lines): real-hardware usage and why CI measurements cannot show the WebKit symptom
- apps/kira-space/frontend/src/studio/views/shared/slick/slickTheme.css:83 (3 lines): multi-step invariant, stacking-context containing block constraints (paint count measured)
- apps/kira-space/frontend/src/studio/views/shared/sqlIdent.ts:1 (4 lines): file doc, trust boundary and dialect decision point
- apps/kira-space/frontend/src/studio/views/shared/sqlIdent.ts:26 (3 lines): upstream-bug workaround, ClickHouse backslash escape in backtick identifiers and NUL handling
- apps/kira-space/frontend/src/studio/views/shared/slick/selection.ts:38 (8 lines): state table, SlickRange[] to Selection kind mapping
- apps/kira-space/frontend/src/studio/editor/MonacoHost.vue:136 (4 lines): real-hardware workaround, WebKit focus check fails for Select All/Undo/Redo (pinned Monaco 0.56.0)
- apps/kira-space/frontend/src/studio/editor/MonacoHost.vue:758 (4 lines): multi-step invariant, single root keeps `$attrs` fallthrough and the pending preview is its child
- apps/kira-space/frontend/src/studio/editor/MonacoHost.vue:763 (3 lines): multi-step invariant, no root data-testid because a static attribute wins the fallthrough merge
- apps/kira-space/frontend/src/studio/views/console/ConsoleSlickGrid.vue:83 (3 lines): file doc, what the grid shares with SlickGridHost.vue and what it omits
- apps/kira-space/frontend/src/studio/views/grpcrequest/state.ts:35 (3 lines): multi-step invariant, event-channel versus control-plane ordering for the streaming subscriber key
- apps/kira-space/frontend/src/studio/views/documents/projection.ts:9 (3 lines): multi-step invariant, undefined versus null result and the explicitAll and empty-selection rules
- apps/kira-space/frontend/src/studio/views/documents/sortDocument.ts:3 (3 lines): grammar, Mongo sort-document syntax with the serializer and parser round-trip and bare-key quoting rule
- apps/kira-space/frontend/src/studio/views/grpcrequest/schemaQuery.ts:18 (3 lines): multi-step invariant, schema cache key holds the raw template and Go hashes the resolved target
- apps/kira-space/frontend/src/studio/views/console/sqlLanguageService.ts:34 (3 lines): grammar or state table, layered schema precedence shared by completion, diagnostics and hover
- apps/kira-space/frontend/src/studio/theme/EngineIcon.vue:15 (3 lines): file doc, icon geometry (24x24 to 16x16 transform), halo copy constants and bundling rule
- apps/kira-space/frontend/src/studio/views/console/explain.ts:10 (3 lines): security model, a merged statement would run a write under EXPLAIN so the raw text is checked
- apps/kira-space/frontend/src/studio/bridge/apiControl.ts:55 (3 lines): wire format, httpSend op routing and the collectionId, environmentId, itemId, incognito and options fields
- apps/kira-space/frontend/src/studio/bridge/port.ts:3 (4 lines): upstream-bug workaround, tsconfig mapping versus Bun mock.module forces a suppress-if-present ts-ignore
- apps/kira-space/frontend/src/studio/api/tabs.ts:64 (3 lines): multi-step invariant, why a saved request keeps the constant 'request' path (duplicate and reuse lookup)
- apps/kira-space/frontend/src/studio/state/schemaColumns.ts:23 (4 lines): grammar or state table, container resolution order for a root-opened console
- apps/kira-space/frontend/src/studio/api/state/history.ts:8 (3 lines): file doc, history query key shape and the enabled-observer invalidation rule
- apps/kira-space/frontend/src/repo/git/graphStream.ts:10 (3 lines): upstream-bug workaround, suppress-if-present ts-ignore kept beside its reason (biome-ignore and ts-ignore lines count toward the group)
