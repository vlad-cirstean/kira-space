# kira.db state audit

Audits all 65 `kira.db` tables against what disk or git can say. Base `d1ae246fb` (P937 result `f1d03e0ea` plus the P938 plan), 2026-12-19. Audit only: owner decides cuts, no code or schema changed.

## Method

Classes (every table, plus any column whose class differs):

- `stay`: `kira.db` is the only source. Owner list: plan day and order, task status, estimates, colours, branch and worktree registration, session records, event timeline. Others join with a named requirement.
- `projection`: last valid parse of a config file, kept for last-good and local keys (`config-files.md`). Not a cut candidate.
- `cache`: derivable from disk or git. Names the rebuild source.
- `leftover`: serves enforcement Kira dropped (review, accept, restore of agent files, held copies, pending revisions). Cut candidate.
- `dead`: no production reader. Cut candidate.

Reader count `R n / W m`: n and m are production functions (no `_test.go`, no `kiraschema_gen.go`) that read or write the table, from a script over each `kiraschema.<Var>` user (function body holds a select/query or insert/update/delete call), hand-corrected where a generic helper hides the use (`settings`, `ui_layout`, history tables). Column counts come from `grep -n` on the Go field (alias-aware: `c := kiraschema.TaskFiles; c.Review`) and on the model field outside `storage/`, followed with `codegraph_explore` to wire and TS consumers. Reader names are `file:function`, at most 4. A reader that exists only for a leftover feature is flagged `(leftover)`.

Tools: `codegraph_explore` (callers, blast radius of `Service.Restore`, `adoptProof`, `snapshotChangeRequests`, `AdeTaskBranch.ChangeRequest`), `grep` for column uses, `schema.sql` golden (65 `CREATE TABLE`), migrations `0141`-`0148`. `review.db` is a separate database: out of scope.

Dead constants found by reading write sites: a CHECK value no write path produces counts as dead value of its column.

## Summary

Tables by class (primary class; column leftovers listed below): stay 44, projection 10, cache 10, leftover 1. A table with mixed columns takes the class of its rows.

Findings, each with its cut id (details in Proposed cuts):

- `task_files.accepted_by`, `accepted_at`, `sha256`, `problem`: dead, R0. C1.
- `task_files.review`, `TaskFilesRepo.Pending`, index `task_files_review`, CHECK value `pending`: leftover (`pending` has no writer since `0143`; `Pending` has no production caller). C2.
- `proof_revisions` pending and draft states, `draft_id`, `reason`, `closed_at`, `name`, `summary`; `proof_sessions.pending_rev`, `state`; `proof_steps.diff`, `origin_ordinal`; `ProofCache.Propose`, `DropPending`, `Accept` split: leftover. Pending never outlives one transaction. C3.
- Restore of proof files from accepted bytes (`RestoreProof`, `proofAccepted`): leftover, owner decision. C4.
- Blob store `task-blobs`, `LiveBlobKeys`, `sweepBlobs`: leftover once proof restore goes and image steps read the proof folder. C5.
- `task_file_intents`: leftover, crash journal for a file layer that no longer enforces. Owner decision. C6.
- `ade_task_handovers.dismissed`, `target_branch_id`, source value `pass`: dead. C7.
- `ade_task_branches.cr_number`, `cr_title`, `cr_state`, `cr_url`: dead archive snapshot, model field has no consumer. C8.
- `proof_task_links.step_id`, `step_name`: dead, never written. C9.
- `connection_metadata_cache.etag`, `kind`: dead. C10.
- `file_handler_previous.bundle_id`, `saved_at`: dead. C11.
- `ade_sessions.mode`: dead constant (`CHECK (mode = 'tui')`). C12.

## Tables

### Tasks and plan

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `ade_tasks` | `*` | stay | R18 / W8: `adetask.go:ListLive`, `GetTask`, `selectTask`, `TaskTitles` +14 | `repos/adetask.go`, `ade` board | Task status, estimate, colour, host, sandbox choice, parent. Nothing on disk says them. |
| `ade_task_plan` | `*` | stay | R6 / W5: `adetask.go:PlanRows`, `ListLive`, `SetPlan`, `Shelve` +2 | `repos/adetask.go`, `ade` board | Plan day, backlog flag and order. |

### Branches, worktrees, setup

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `ade_task_branches` | `*` | stay | R9 / W21: `adetask.go:queryBranches`, `GetBranch`, `AddBranch`, `DetachBranch` +5 | `repos/adetask.go`, `ade` | Branch and worktree registration, stacking (`base_branch_id`, `queued_after`), merged tip. |
| `ade_task_branches` | `cr_number`, `cr_title`, `cr_state`, `cr_url` | dead | R0 outside storage / W1: `ade/archive.go:snapshotChangeRequests` via `SetBranchChangeRequests`. `scanAdeTaskBranch` fills `AdeTaskBranch.ChangeRequest`; no function reads it. | `repos/adetask.go` | None found. Live CR state comes from `git_host_change_requests`. C8. |
| `ade_task_branches` | `review_comments` | stay | R1: `ade/reviewcomments.go:restoreReviewComments` | `ade/reviewcomments.go` | Snapshot of a review session's comments across archive and restore; no other source. |
| `ade_branch_marks` | `*` | stay | R2 / W2: `adefacts.go:Marks`, `DeleteMarksNotIn` | `repos/adefacts.go` | Tip last seen contained in a target or environment; git cannot say it once the branch moves or is deleted. |
| `ade_env_state` | `*` | cache | R1 / W2: `adefacts.go:EnvStates` | `repos/adefacts.go` | Last deploy sha and result per environment. Rebuild: rerun the deploy script; cut costs the "prev sha" display until then. |
| `ade_worktree_setup` | `*` | stay | R3 / W3: `adetask.go:GetSetup`, `selectSetup`, `FailRunningSetups` | `repos/adetask.go` | Setup run state, exit code, note; process outcome has no disk copy. |
| `ade_repo_config` | `*` | stay | R3 / W3: `aderepoconfig.go:List`, `Folders`, `SetFolderHidden` | `repos/aderepoconfig.go` | How a repo was registered (`added` or other). |
| `ade_folders` | `*` | stay | R4 / W5: `aderepoconfig.go:Folders`, `FolderHidden`, `ApplyFolderHidden` +1 | `repos/aderepoconfig.go` | Watched and hidden folder flags. |
| `code_repos` | `*` | stay | R7 / W8: `coderepos.go:List`, `Get`, `Reorder` +4 | `repos/coderepos.go` | Registered repos, order, colour, hidden state. |
| `ade_review_windows` | `*` | stay | R4 / W3: `windows.go:List`, `adereview.go:KeysByTask`, `selectWindow`, `PurgeAll` | `repos/adereview.go` | Which window reviews which branch. |

### Sessions, logs, sandbox

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `ade_sessions` | `*` | stay | R7 / W14: `adesessions.go:ListTask`, `ListRunning`, `TakeRestoreSessions`, `ProviderOfAgentSession` +3 | `repos/adesessions.go`, `ade/tracker.go` | Session records, restart restore (`restore_pending`, `restore_working`: read in `ade/restore.go`), last tool and message for the board. |
| `ade_sessions` | `mode` | dead | R: 3 comparisons with the constant (`ade/recover.go:64`, `stopgate.go:47`, `timelineactions.go:320`) / W: insert default | `repos/adesessions.go` | `CHECK (mode = 'tui')`: one possible value. C12. |
| `ade_session_sandbox` | `*` | stay | R1 / W3: `adesessionsandbox.go:Badges` | `repos/adesessionsandbox.go` | Sandbox policy a session started with, denial count and list. |
| `ade_logs` | `*` | stay | R2 / W2: `adelogs.go:Page`, `Append` | `repos/adelogs.go` | Run and setup output headers. |
| `ade_log_chunks` | `*` | stay | R3 / W3: `adelogs.go:Page`, `Append`, `trimLogTail` | `repos/adelogs.go` | Run and setup output text; the process is gone, no other copy. |

### Events and timeline

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `ade_task_events` | `*` | stay | R6 / W3: `adetaskevent.go:selectEvents`, `latestEventQuery`, `UndeliveredRequests`, `SandboxDenials` +2 | `repos/adetaskevent.go`, `ade/timeline.go` | The event timeline. `delivered_at` read by the mailbox (`ade/mailbox.go:UndeliveredMessages`). Kind `auto.accept` with cause `task.create` stays: read by `timelineLine.ts` and `AdeTimelineEntry.vue`; only the name is old. |

### Task files and proofs

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `task_files` | `*` | cache | R7 / W2: `taskfiles.go:Files`, `File`, `FilesUnder`, `LiveBlobKeys` +3 | `repos/taskfiles.go`, `taskfiles` service, `ade/details.go` | One row per file Kira put in a task folder: size, version and hash seen at last sync. Rebuild: list the folder and hash each file. A cut costs one re-parse per file per start. |
| `task_files` | `kind` | cache | R2: `ade/details.go:mirror`, `ade/details.go:dropStale` | `ade/details.go` | Picks mirrored kinds (note, draft, handover, links). |
| `task_files` | `size`, `version` | cache | R4: `submit.go:settledFile`, `proofunit.go:unitUnchanged`, `ade/details.go:writeWanted` +1 | `taskfiles/submit.go` | Skip a re-read when disk size and version match. |
| `task_files` | `accepted_sha256` | cache | R5 / W4: `submit.go:one`, `ade/details.go:writeWanted` stay; `proofunit.go:RestoreProof` (leftover), `ade/detailshandlers.go:proofAccepted` (leftover), `repos/taskfiles.go:LiveBlobKeys` (leftover) | `taskfiles/submit.go`, `ade/details.go` | Last hash Kira wrote or accepted. `one` skips a parse when disk equals it; `writeWanted` leaves an edit on disk that differs from it. Stays as "last synced hash". |
| `task_files` | `review` | leftover | R4 / W6: `submit.go:settledFile`, `proofunit.go:unitUnchanged`, `ade/details.go:mirror`, `ade/details.go:writeWanted`. `TaskFilesRepo.Pending` has 0 production callers. Values written: `accepted`, `invalid`; `pending` has no writer since `0143`. | `taskfiles/submit.go` | Only "is the row accepted" gates, to re-evaluate an invalid file. A missing row gives the same result. C2. |
| `task_files` | `accepted_by`, `accepted_at` | dead | R0 / W4: `write.go:Write`, `write.go:Adopt`, `submit.go:putRow`, `proofunit.go:putUnitRows` | `taskfiles` | None. Scanned and written, never read. C1. |
| `task_files` | `sha256`, `problem` | dead | R0 / W5 and W4: `submit.go:putRow`, `markInvalid`, `proofunit.go:unitInvalid`, `write.go:Write` +2 | `taskfiles` | None. `sha256` equals `accepted_sha256` on every accepted row; `problem` restates the message returned in `FileResult`. C1. |
| `task_file_intents` | `*` | leftover | R1 / W2: `taskfiles.go:Intents`. Callers: `taskfiles/write.go:Recover`, `submit.go` (open-intent skip) | `repos/taskfiles.go`, `taskfiles/write.go` | Crash journal around `Service.Write`/`Delete`: finish or drop at start. Without it a Kira write cut short looks like an agent edit with identical content, a no-op diff. Owner decision. C6. |
| `proof_sessions` | `*` | cache | R9 / W6: `proofcache.go:ByTaskSlug`, `SlugsOfTask`, `NameTakenBy`, `proof.go:Session`, `TaskSessions` +4 | `repos/proof.go`, `repos/proofcache.go`, `proof` | Parsed proof folder (name, summary, current revision). Rebuild: parse `proofs/<slug>/proof.md`. A cut costs a re-parse and loses step view state. |
| `proof_sessions` | `state`, `pending_rev` | leftover | `state`: R3 (filters `= 'closed'`: `Session`, `revs`, `Delete`), only `closed` is written (`ProofCache.Create`). `pending_rev`: R4 / W3 inside one transaction (`Propose` sets it, `Accept` or `DropPending` clears it). At rest always NULL. | `repos/proofcache.go`, `repos/proof.go` | None at rest. C3. |
| `proof_revisions` | `*` | cache | R5 / W5: `proof.go:Revision`, `Accept`, `stepOfFinishedRevision`, `proofcache.go:Propose` +1 | `repos/proof.go`, `repos/proofcache.go` | Current revision header. One revision exists at rest. |
| `proof_revisions` | `state`, `draft_id`, `reason`, `closed_at`, `name`, `summary` | leftover | `state`: writes `current`, `pending` (never `draft`). `draft_id`: R0 (scanned into `ProofRevisionRow.DraftID`, no consumer) / W0. `reason`: always `''` (R1 to wire `proofRevisionSchema.reason`, 0 TS readers). `closed_at`: R0 / W2. `name`, `summary`: pending-edit carriers, read once in `Accept`. | `repos/proofcache.go` | None at rest. C3. |
| `proof_steps` | `*` | cache | R7 / W3: `proof.go:Steps`, `Step`, `proofcache.go:Steps`, `repos/taskfiles.go:LiveBlobKeys` (leftover) +3 | `repos/proof.go`, `proof/service.go` | Parsed steps and payload bytes for the proof window. Rebuild: parse the folder. |
| `proof_steps` | `diff`, `origin_ordinal` | leftover | R2 each: `proof.go:Accept` (view-state carry join on `diff = 'unchanged'`), `proof/service.go:meta` to wire `diff`, `originOrdinal`; TS consumers 0 (`packages/shared/domain/proof.ts` declares, no reader) / W2: `proofcache.go:insertSteps` | `repos/proof.go`, `taskfiles/proofunit.go` | Only the view-state carry across an edit. Carry by `step_key` equality instead. C3. |
| `proof_task_links` | `*` | cache | R7 / W2: `proofcache.go:ByTaskSlug`, `SlugOf`, `LinkOf`, `proof.go:TaskSessions` +3 | `repos/proofcache.go`, `proof/tasklink.go` | Proof to task and slug link. Rebuild: the folder name under the task. |
| `proof_task_links` | `step_id`, `step_name` | dead | R1 (scan in `TaskSessions`, to wire `stepId`, `stepName`; 0 TS readers) / W0: `ProofCache.Create` writes neither, always `''` | `repos/proof.go` | None. C9. |
| `proof_view_state` | `*` | stay | R3 / W2: `proof.go:ViewStates`, `SetViewState`, `Accept` | `repos/proof.go`, `proof` | The user's per-step view choice in the proof window; nothing on disk says it. |

### Artifacts and handovers

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `ade_task_artifacts` | `*` | stay | R3 / W6: `adeartifact.go:Artifacts`, `selectArtifacts`, `UpsertArtifact` | `repos/adeartifact.go`, `ade/foundlinks.go` | Links an agent or the user attached to a task; the DB is the source, `links.yaml` renders it. |
| `ade_task_found_link_dismissals` | `*` | stay | R2 / W1: `adeartifact.go:FoundLinkDismissals`, `ade/foundlinks.go` | `repos/adeartifact.go` | URLs the user dismissed from found links. |
| `ade_task_handovers` | `*` | stay | R9 / W10: `adehandover.go:HandoverPage`, `LatestHandovers`, `boardHandovers`, `detailscache.go:DraftOf` +5 | `repos/adehandover.go`, `repos/detailscache.go`, `ade/handover.go` | The notes and handovers between steps; the task folder files mirror them, the DB holds the text. Columns `finished` (read by `AdeNoteEntry.vue`) and `edited` (read by `AdeAgentDialog.vue`) have wire readers. |
| `ade_task_handovers` | `dismissed`, `target_branch_id`, source value `pass` | dead | `dismissed`: R0 (scan, copied to wire `dismissed`, 0 TS readers) / W0. `target_branch_id`: 0 Go refs by name, always the default `''`, only a part of the unique index `ade_task_handovers_draft`. `pass`: `AdeHandoverSourcePass` has 0 Go uses; the frontend still handles it (`notes/noteChain.ts`, `Handover.source` in `wire.ts`, i18n `space.ade.orchestrator.chain.pass.title`, `space.ade.orchestrator.chain.pass.label`, `space.ade.notes.author.pass.aria`). | `repos/adehandover.go` | None. C7. |

### Git host and change requests

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `git_host_change_requests` | `*` | cache | R3 / W3: `githostchangerequests.go:NewestPerBranch`, `byHeadQuery`, `openQuery` | `repos/githostchangerequests.go`, `gitsession/crsync.go` | Host CR list for the branch glyph. Rebuild: host sync (needs the network). A cut loses offline CR state. `comment_count`, `review_count` reach `ade/board.go:wireChangeRequest`. |
| `git_host_sync_state` | `*` | cache | R2 / W2: `githostchangerequests.go:SyncState`, `PruneIdle` | `repos/githostchangerequests.go` | Watermark, etag, backfill cursor for the host sync; a cut forces a full backfill. |
| `ade_tracked_items` | `*` | cache | R1 / W1: `trackeditems.go:List` | `repos/trackeditems.go`, `ade` CR watcher | Last seen state of watched host items, to detect change. Rebuild: host fetch. |

### DB module

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `connections` | `*` | projection | R11 / W4: `connections.go:List`, `Get`, `connfiles/loader.go:RecordOf`, `projection.go:Snapshot` +7 | `repos/connections.go`, `connfiles` | Last valid parse of the connection files (`config_json`) plus local keys: `mask_correlation_key`, sort order. |
| `connection_mask_rules` | `*` | projection | R4 / W1: `maskrules.go:ListForConnection`, `Get`, `connfiles/projection.go:syncMasks` +1 | `repos/maskrules.go`, `connfiles/projection.go` | Parse of the mask rules in the connection file. |
| `connection_mask_reviewed` | `*` | projection | R2 / W1: `maskreview.go:ListForConnection`, `connfiles/projection.go:syncReviewed` | `repos/maskreview.go`, `connfiles/projection.go` | Reviewed column list from the connection file. |
| `connection_metadata_cache` | `*` | cache | R2 / W3: `metadata_cache.go:readPayload`, `Put` | `repos/metadata_cache.go`, `tree/service.go` | Cached tree reads. Rebuild: the live engine; a cut costs latency and offline browsing. |
| `connection_metadata_cache` | `etag`, `kind` | dead | `etag`: R0 / W1 (always `nil`). `kind`: R0 / W1; `Get` reads only `payload_json`, kind lives inside the payload. | `repos/metadata_cache.go` | None. C10. |
| `connection_saved_queries` | `*` | stay | R3 / W5: `saved_queries.go:savedQueryList`, `listByKindQuery`, `mustGet` | `repos/saved_queries.go` | The user's saved filters and consoles. |
| `connection_filter_history` | `*` | stay | R2 / W2: `filter_history.go:List`, `capNewest` | `repos/filter_history.go` | Recent filters per table. |
| `ade_db_audit` | `*` | stay | R2 / W6: `dbaudit.go:ListForTask`, `StartCall` | `repos/dbaudit.go`, `dbaudit` | Audit of agent DB calls and approvals; Kira is the only recorder. |

### API module

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `api_collections` | `*` | projection | R9 / W2: `collections.go:listCollections`, `GetCollection`, `LoadTree`, `apifiles/project.go:recordCollection` +5 | `repos/collections.go`, `apifiles` | Last valid parse of the collection files. |
| `api_items` | `*` | projection | R6 / W4: `collections.go:listItems`, `GetItem`, `LoadTree`, `apifiles/project.go:loadItemRows` +2 | `repos/collections.go`, `apifiles` | Last valid parse of requests and folders. |
| `api_variables` | `*` | projection | R2 / W1: `collections.go:LoadTree`, `environments/project.go:forget` | `repos/variables.go` | Variable parse; secret values live in `secret_values`. |
| `api_variable_history` | `*` | stay | R2 / W2: `variables.go:history`, `revealHistory` | `repos/variables.go` | Local value history, never on disk. |
| `api_response_history` | `*` | stay | R3 / W3: `response_history.go:List`, `Get`, `SweepOrphans` | `repos/response_history.go` | Past responses; capped by age and bytes. |
| `api_grpc_history` | `*` | stay | R3 / W3: `grpc_history.go:List`, `Get`, `SweepOrphans` | `repos/grpc_history.go` | Past gRPC calls; capped by age and bytes. |

### Scripts and runs

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `scripts` | `*` | projection | R5 / W4: `scripts/repo.go:List`, `Get`, `Reorder`, `Snapshot` +1 | `internal/scripts` | Last valid parse of script files plus sort order. |
| `script_collections` | `*` | stay | R3 / W3: `repo.go:ListCollections`, `ReorderCollections`, `pruneCollections` | `internal/scripts` | Collection order set in the UI. |
| `script_runs` | `*` | stay | R16 / W12: `scriptruns/repo.go:Get`, `ListQuery`, `Live`, `TakeRestore` +12 | `internal/scriptruns` | Run records, restart restore, outcome. |
| `script_run_logs` | `*` | stay | R4 / W1: `repo.go:QueryLog`, `ReadLog`, `LastLogSeq` +1 | `internal/scriptruns` | Run output; no other copy. |

### Environments and variables

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `environments` | `*` | projection | R8 / W5: `environments.go:ListEnvironments`, `environments/store.go:reindex`, `lifecycle.go:Reorder`, `project.go:record` +4 | `repos/environments.go`, `environments` | Parse of environment files, active flag and order are local. |
| `environment_variables` | `*` | projection | R1 / W1: `environments/project.go:forget` and `repos/environments.go` list | `repos/environments.go` | Variable parse; secrets in `secret_values`. |
| `environment_variable_history` | `*` | stay | R1 / W1: `repos/variablerows.go:history` | `repos/environments.go` | Local value history. |
| `secret_values` | `*` | stay | R5 / W6: `secrets/store.go:Open`, `Names`, `connfiles/secrets.go:Taken`, `environments/secrets.go:Copy` +1 | `internal/secrets` | Encrypted secret values; must not be in files. |

### Docker restore

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `docker_restore_engines` | `*` | stay | R1 / W2: `docker_restore.go:LoadRestore` | `repos/docker_restore.go`, `sessionrestore` | Engine boot state for the restart offer. |
| `docker_restore_containers` | `*` | stay | R1 / W1: `docker_restore.go:LoadRestore` | `repos/docker_restore.go` | Containers seen running, for the restart offer. |

### Mobile

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `mobile_devices` | `*` | stay | R2 / W4: `mobiledevices.go:ByID`, `List` | `repos/mobiledevices.go`, `mobileweb` | Paired devices and token hashes. |
| `mobile_trusted_network` | `*` | stay | R1 / W2: `mobiletrustednetwork.go:Get` | `repos/mobiletrustednetwork.go` | The trusted network for pairing. |

### App shell

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `windows` | `*` | stay | R5 / W6: `appstorage/window.go:List`, `Exists`, `GetMode`, `EnsureExists` +1 | `internal/appstorage`, `repos/adereview.go` | Window registry and bounds. |
| `tabs` | `*` | stay | R3 / W3: `tabs.go:List`, `Move`, `history.go:SweepOrphans` | `repos/tabs.go` | Open tabs and their state. |
| `ui_layout` | `*` | stay | R1 / W1: `layout.go:GetAll`, `Set` | `repos/layout.go` | Panel sizes. |
| `settings` | `*` | stay | R1 / W1: `settings.go:GetAll`, `Set` | `repos/settings.go`, `internal/appsettings` | User settings leaves. |
| `op_log` | `*` | stay | R2 / W4: `oplog.go:recentQuery`, `pruneCountQuery` | `repos/oplog.go`, `oplog` | Operations panel history; `repeat_count` reaches `OperationsPanel.vue`. |
| `file_handler_previous` | `*` | stay | R1 / W2: `filehandlerprevious.go:Get` | `repos/filehandlerprevious.go`, `filehandlers` | The OS handler Kira replaced, to restore it. |
| `file_handler_previous` | `bundle_id`, `saved_at` | dead | R0 / W1 each: `Put` only; `Get` selects `app_path` | `repos/filehandlerprevious.go` | None. C11. |

### Runner

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `hosts` | `*` | stay | R2 / W3: `hosts/store.go:Get`, `List` | `internal/hosts` | Docker host definitions. |
| `host_git_ops` | `*` | stay | R1 / W1: `hostgitops.go:ListByHost` | `repos/hostgitops.go` | Ops a host routed to the desktop, for replay and display. |
| `runner_grants` | `*` | stay | R1 / W3: `runnergrants.go:List` | `repos/runnergrants.go` | Token grants of runner sessions, kept across a restart. |
| `runner_sessions` | `*` | stay | R4 / W3: `runnersessions.go:LastSeq`, `ListByHost`, `HostIDs`, `HostOf` | `repos/runnersessions.go` | Runner reattach state. |

### Config projection

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `config_last_valid` | `*` | projection | R1 / W6: `configfs/table.go:Snapshot` | `internal/configfs` | Last valid parse per file, shown while a file is broken. |

### Schema version

| Table | Column | Class | Readers | Owner | Requirement |
|---|---|---|---|---|---|
| `schema_version` | `*` | stay | R1 / W1: raw SQL in `storage/db.go` | `storage/db.go` | Migration level. |

## Outside kira.db

| Item | Class | Readers | Owner | Requirement |
|---|---|---|---|---|
| Blob store `<home>/task-blobs` (`store.Blobs`) | leftover | `Put`: `proofunit.go:unitApply`. `Get`: `proofunit.go:RestoreProof` (leftover), `ade/detailshandlers.go:proofAccepted` (leftover), `proof/service.go:imageData` (display: image step bytes shown in the proof window). `Sweep`: `ade/details.go:sweepBlobs` with `LiveBlobKeys`. | `taskfiles/store/blobs.go`, `appwire/dbmodule.go` | Restore reads it only for proof files. Display reads it for image steps; the task folder (`<home>/tasks/<id>`, not removed on archive: `removeTaskDir` clears `<home>/ade/tasks`) holds the same bytes. C5. |
| Task folder mirror `<home>/tasks/<id>` | cache | Files layer (`taskfiles`, `ade/details.go:mirror`) | `ade/details.go` | Rendered from DB state (README, task.yaml, state.yaml, notes, links) and agent-written files; agent files have no other copy. Kira-owned files rebuild from the DB. |

## Proposed cuts

No cut ships here. Migration numbers are placeholders (`0149+`). Order is suggested landing order.

### C1: task_files dead columns

- **What**: `task_files.accepted_by`, `accepted_at`, `sha256`, `problem`; `model.TaskFile.AcceptedBy/AcceptedAt/SHA256/Problem`; their writes.
- **Class and readers**: dead, R0 (see Task files and proofs).
- **Migration**: `ALTER TABLE task_files DROP COLUMN` four times. Allowed: no index, FK, PK or UNIQUE; `accepted_at`'s own CHECK is fine. Keep `accepted_sha256`.
- **Code blast radius**: `repos/taskfiles.go` (`taskFileCols`, `scanTaskFile`, `PutFile`), `taskfiles/write.go` (Write, Adopt), `submit.go` (`putRow`, `markInvalid`, `one`), `proofunit.go` (`unitInvalid`, `putUnitRows`), `storage/model/taskfile.go`; regenerate `kiraschema_gen.go` and `schema.sql`; tests that build `model.TaskFile` literals. No frontend or phone surface.
- **Depends on**: none.
- **Owner decision**: none.
- **Risk**: none; no reader.

### C2: task_files.review

- **What**: `task_files.review`, index `task_files_review`, CHECK values, `TaskFilesRepo.Pending`, `model.TaskFileAccepted/Pending/Invalid`, invalid-row writes in `markInvalid`, `unitInvalid`. An invalid file keeps its last accepted row unchanged.
- **Class and readers**: leftover, R4 gates plus `Pending` with 0 production callers.
- **Migration**: first `DELETE FROM task_files WHERE review = 'invalid' AND accepted_sha256 = ''` (rows that exist only to mark invalid), then `DROP INDEX task_files_review`, then `ALTER TABLE task_files DROP COLUMN review`.
- **Code blast radius**: `submit.go` (`settledFile`, `one`, `markInvalid`), `proofunit.go` (`unitUnchanged`, `unitInvalid`), `ade/details.go` (mirror loop, `writeWanted`), `repos/taskfiles.go`, `model/taskfile.go`; `submit_test.go` and `helpers_test.go` cases on invalid rows.
- **Depends on**: C1 (same table, fewer columns to rewrite); not required.
- **Owner decision**: none; an invalid file is re-read on each submit, as today.
- **Risk**: a gone invalid file leaves no row, so nothing to clean; one extra parse per submit for an unchanged invalid file.

### C3: proof pending, draft and provenance machinery

- **What**: `proof_revisions.state`, `draft_id`, `reason`, `closed_at`, `name`, `summary`; `proof_sessions.pending_rev`, `state`; `proof_steps.diff`, `origin_ordinal`; `ProofCache.Propose`, `DropPending`, `Accept` become one `Replace` that swaps the current revision and carries view state by `step_key`; wire `diff`, `originOrdinal`, revision `reason`; `proofDiffSchema`, `proofStepMetaSchema.diff/originOrdinal`, `proofRevisionSchema.reason` in `packages/shared/domain/proof.ts`; bindings regenerate.
- **Class and readers**: leftover (see rows). `Propose` and `Accept` run in one transaction (`proofunit.go:edit`), so pending never outlives a write.
- **Migration**: `proof_steps`: `ALTER TABLE ... DROP COLUMN diff`, `origin_ordinal` (own CHECKs, not indexed). `proof_sessions`: `DROP COLUMN pending_rev`, `state` (index `proof_sessions_closed` is on `closed_at`, unaffected). `proof_revisions`: `draft_id` is UNIQUE, so rebuild: `CREATE TABLE proof_revisions_new (session_id, rev, created_at, PK)`, copy rows with `state = 'current'`, drop, rename; `-- kira:foreign-keys off` because `proof_steps (session_id, rev)` points in.
- **Code blast radius**: `repos/proof.go` (`Accept`, `Revision`, `revs`, `Session`, `Delete`, `stepOfFinishedRevision`, `TaskSessions`), `repos/proofcache.go`, `taskfiles/proofunit.go` (`edit`, `propose`, `diffRows`, `originsOf`), `proof/service.go` (`meta`, `revision`), `ade/proof.go`; frontend `packages/shared/domain/proof.ts`, `apps/kira-space/frontend/src/studio/proof/tabHost.ts`. No phone surface found.
- **Depends on**: none.
- **Owner decision**: keep view-state carry across an edit (carry by `step_key`), yes or no.
- **Risk**: a step moved without a key change keeps its view state only if `step_key` is stable; none lost on downgrade (rows rebuild from the folder).

### C4: proof restore

- **What**: `Service.RestoreProof`, `detailsHandlers.proofAccepted`, the proof branch of `Service.Restore`, and the proof-kind callers of `restoreResult` in `submit.go`. `adoptProof` stays (recovery). Restore of Kira-owned files (README, task.yaml, state.yaml) renders from DB state and stays.
- **Class and readers**: leftover; readers `proofunit.go:RestoreProof` (`AcceptedSHA256` + `Blobs.Get`), `ade/detailshandlers.go:proofAccepted`.
- **Migration**: none.
- **Code blast radius**: `taskfiles/write.go`, `taskfiles/submit.go`, `taskfiles/proofunit.go`, `ade/detailshandlers.go`; flow tests for proof restore.
- **Depends on**: none.
- **Owner decision**: drop restore of agent-edited proof files, yes or no. If yes an edited proof file stays as edited, parsed like any other write.
- **Risk**: an agent edit that breaks a proof file is no longer undone by Kira; it reports invalid as it does for other kinds.

### C5: blob store

- **What**: `store.Blobs`, `<home>/task-blobs`, `TaskFilesRepo.LiveBlobKeys`, `sweepBlobs`, `blobGrace`, `ProofConfig.Blobs`, `ImageMeta.SHA256` (`proofmd.go:441`). `proof/service.go:imageData` reads the image from the proof folder (`ImageMeta.File`).
- **Class and readers**: leftover once C4 lands; display reader `proof/service.go:imageData`.
- **Migration**: none (files outside `kira.db`; delete `task-blobs` at start of the next minor).
- **Code blast radius**: `taskfiles/store/blobs.go`, `appwire/dbmodule.go`, `ade/details.go`, `ade/archive.go`, `ade/proof.go`, `proof/service.go`, `taskfiles/proofunit.go:unitApply`; images of host tasks read through `hostStore`.
- **Depends on**: C4.
- **Owner decision**: proof images of a task whose folder the user deleted disappear, yes or no.
- **Risk**: image display depends on the folder being present; host tasks need the host up.

### C6: task_file_intents

- **What**: table `task_file_intents`, `putIntent`, `dropIntent`, `Recover`, `recoverOne`, `Intents`, the open-intent skip in `submit.go:one`, `TaskFilesTx.PutIntent`, `DeleteIntent`.
- **Class and readers**: leftover, R1.
- **Migration**: `DROP TABLE task_file_intents`.
- **Code blast radius**: `taskfiles/write.go`, `submit.go`, `index.go`, `repos/taskfiles.go`, `ade/detailsstart.go`; crash-recovery flow tests.
- **Depends on**: C1, C2 recommended (one index shape left to reason about).
- **Owner decision**: accept a start-time submit of every task folder as recovery, yes or no. A write cut short between disk and DB then looks like an agent edit with the same content.
- **Risk**: crash window moves from journal to re-read; a cut-short Kira delete of a file reappears as a gone file and the cache drops its entry.

### C7: handover dead columns

- **What**: `ade_task_handovers.dismissed`, `target_branch_id`, CHECK value `pass`; `AdeHandoverSourcePass`; wire `dismissed` and `wire.ts` field; index `ade_task_handovers_draft` re-created on `(task_id, from_step_id)`.
- **Class and readers**: dead.
- **Migration**: `DROP INDEX ade_task_handovers_draft`, `ALTER TABLE ... DROP COLUMN dismissed`, `DROP COLUMN target_branch_id`, `CREATE UNIQUE INDEX ... (task_id, from_step_id) WHERE state = 'draft'`. The `source` CHECK needs a table rebuild: `CREATE ade_task_handovers_new`, copy, drop, rename, recreate three indexes; `-- kira:foreign-keys off` is not needed (no FK points in).
- **Code blast radius**: `repos/adehandover.go`, `repos/detailscache.go`, `storage/model/adehandover.go`, `ade/handover.go`, `bridge/adewire/wire.go`, `apps/kira-space/frontend/src/ade/v2/wire.ts`, `apps/kira-space/frontend/src/ade/v2/notes/noteChain.ts` (`NoteAuthor`, icon, aria, title branches), the three `pass` i18n keys in `packages/theme/src/i18n/en.json`.
- **Depends on**: none.
- **Owner decision**: none.
- **Risk**: none; a `pass` row cannot exist.

### C8: branch change request snapshot

- **What**: `ade_task_branches.cr_number`, `cr_title`, `cr_state`, `cr_url`; `AdeTaskBranch.ChangeRequest`, `AdeChangeRequest`, `AdeTaskRepo.SetBranchChangeRequests`, `ade/archive.go:snapshotChangeRequests` and its call in `archive.go` and `taskbranches.go:afterDetach`.
- **Class and readers**: dead, no consumer of the model field (blast radius of `AdeChangeRequest`: scan, snapshot, instantiate).
- **Migration**: `ALTER TABLE ade_task_branches DROP COLUMN` four times (own CHECK on `cr_number` is fine; no index uses them).
- **Code blast radius**: `repos/adetask.go` (`adeTaskBranchColumns`, `scanAdeTaskBranch`), `model/adetask.go`, `ade/archive.go`, `ade/taskbranches.go`, `repos/adetask_detach_test.go`, `adetask_restore_test.go`.
- **Depends on**: none.
- **Owner decision**: none; confirm the archived view reads live CRs.
- **Risk**: archive stops waiting up to `archiveSnapshotTimeout` for the host.

### C9: proof_task_links dead columns

- **What**: `proof_task_links.step_id`, `step_name`; `proof.TaskLink.StepID/StepName` and wire.
- **Class and readers**: dead.
- **Migration**: `ALTER TABLE proof_task_links DROP COLUMN` twice.
- **Code blast radius**: `repos/proof.go` (`TaskSessions`), `proof/tasklink.go`, bindings.
- **Depends on**: none.
- **Owner decision**: none.
- **Risk**: none.

### C10: connection_metadata_cache dead columns

- **What**: `etag`, `kind`.
- **Class and readers**: dead.
- **Migration**: `ALTER TABLE connection_metadata_cache DROP COLUMN` twice.
- **Code blast radius**: `repos/metadata_cache.go:Put`.
- **Depends on**: none.
- **Owner decision**: none.
- **Risk**: none.

### C11: file_handler_previous dead columns

- **What**: `bundle_id`, `saved_at`; the `bundleID` argument of `Put`.
- **Class and readers**: dead.
- **Migration**: `ALTER TABLE file_handler_previous DROP COLUMN` twice (`saved_at` own CHECK is fine).
- **Code blast radius**: `repos/filehandlerprevious.go`, `filehandlers/filehandlers.go:206`.
- **Depends on**: none.
- **Owner decision**: none.
- **Risk**: none.

### C12: ade_sessions.mode

- **What**: `ade_sessions.mode`, `model.AdeSessionModeTUI` and the three comparisons (`recover.go:64`, `stopgate.go:47`, `timelineactions.go:320`), `MarkRestore` and `ListRunning` filters on it.
- **Class and readers**: dead constant.
- **Migration**: `ALTER TABLE ade_sessions DROP COLUMN mode` (own CHECK is fine; not indexed).
- **Code blast radius**: `repos/adesessions.go`, `model`, `ade/recover.go`, `ade/stopgate.go`, `ade/timelineactions.go`.
- **Depends on**: none.
- **Owner decision**: none, unless a second session mode is planned.
- **Risk**: none.

## Kept on purpose

- `task_files.accepted_sha256`: the mirror's unsettled-edit check (`ade/details.go:writeWanted`) and the submit shortcut (`submit.go:one`) need the last hash Kira wrote. It stays as "last synced hash".
- `ade_task_handovers`: the DB holds the note text; task folder files mirror it. Not derivable.
- `ade_task_artifacts`: the DB is the source of links; `links.yaml` renders it.
- `ade_task_events` kind `auto.accept` (cause `task.create`): read by the timeline UI. Only the name is old; renaming is not a cut.
- `ade_branch_marks`: records a past git fact git forgets after the branch moves.
- `git_host_change_requests`, `git_host_sync_state`, `ade_tracked_items`: offline CR state and sync watermark; a cut forces a full backfill.
- `connection_metadata_cache`: tree latency and offline browsing.
- `proof_view_state`: the user's view choices.
- Projection rows (`connections`, `connection_mask_rules`, `connection_mask_reviewed`, `api_collections`, `api_items`, `api_variables`, `scripts`, `environments`, `environment_variables`, `config_last_valid`): last-good and local keys per `config-files.md`; requirement still live.
- `ade_task_branches.review_comments`: restored on unarchive by `restoreReviewComments`.
- Restore of Kira-owned task files (`Service.Restore`, `restoreResult`): renders from DB state through the handler, needs no stored copy; no state to cut.
- Table-level `stay` rows: records with no copy on disk (session, run, log, audit, history, secret, mobile, window, layout, settings).
