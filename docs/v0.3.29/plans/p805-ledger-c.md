# P805 ledger, Stream C

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/appwire/appwire.go:1 (4 lines): package doc, composition root and its layering position.
- apps/kira-space/internal/bridge/adewire/wire.go:1 (4 lines): package doc, wire contract rules (always present, pointer nullable).
- apps/kira-space/internal/connections/service.go:699 (3 lines): multi-step invariant, attemptConnect step order and abort check points.
- apps/kira-space/internal/ipcfixture/frozen.go:277 (4 lines): state table, the three kafka Group-section row masks and why each differs.
- apps/kira-space/internal/apivars/resolve.go:48 (3 lines): grammar, ParseReference all-or-nothing pipeline rules.
- apps/kira-space/internal/apivars/resolve.go:95 (4 lines): multi-step invariant, which kinds get sanitized and what onResolved receives.
- apps/kira-space/internal/apivars/resolve.go:207 (3 lines): security model, nested deferred secret refs and why pipelines skip them.
- apps/kira-space/internal/grpcclient/descriptors.go:148 (3 lines): cache-key invariant, why metadata values are excluded and the key is mode-aware.
- apps/kira-space/internal/bridge/openedfiles.go:93 (4 lines): security model, TerminalResolve trust boundary and what a result may be.

## Cross-stream

## Judged unchanged

Every comment judged, all pass R1-R9.

- apps/kira-space/internal/appwire: wire_test.go
- apps/kira-space/internal/bridge: agentnotify.go, agentport.go, agentusage.go, apidata.go, capture.go, configsync.go, connectionconfig.go, connections_test.go, console.go, dbmcp_api.go, dbmcp_exec.go, dbmcp_scripts.go, dbmcp_tables.go, dbmcp_test.go, filehandlers.go, files_test.go, filters.go, gitcredential.go, githost_test.go, gitservice.go, gitservice_review.go, gitservice_writes.go, gitwindows_test.go, keptvars.go, link_test.go, maskreview.go, mobilelaunch.go, mobilelaunch_test.go, mobilenet_test.go, openedfiles.go, ops.go, proof.go, proofclip.go, proofshots.go, sessionrestore.go, settings.go, studio_events.go, tabs.go
- apps/kira-space/internal/bridge/adewire: channels.go, details.go, results.go, steps.go, wire_test.go
