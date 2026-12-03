# P805 ledger, Stream C

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/preconnect/supervisor.go:1 (3 lines): package doc: sidecar lifecycle contract
- apps/kira-space/internal/preconnect/supervisor.go:149 (5 lines): Start: error conditions, ctx race, ready override
- apps/kira-space/internal/preconnect/supervisor.go:477 (5 lines): killEntry: recycled-pid safety and unreachable-descendant giveup
- apps/kira-space/internal/preconnect/tail.go:15 (3 lines): push: unbounded-carry hazard and capCarry guard
- apps/kira-space/internal/tree/service.go:1 (3 lines): package doc: cache-aside and validator rationale
- apps/kira-space/internal/tree/service.go:102 (3 lines): getCached: staleness rule, string floor compare
- apps/kira-space/internal/localauth/evaluate_darwin.go:3 (3 lines): build constraint, why this file is logic-free and cannot build off macOS.
- apps/kira-space/internal/localauth/localauth.go:1 (3 lines): package doc, reveal gate and where decisions live.
- apps/kira-space/internal/localauth/localauth.go:35 (3 lines): security rationale, why the grace window is fixed.
- apps/kira-space/internal/mcpauth/helperscript.go:21 (3 lines): undocumented CLI contract, headersHelper output and mode.
- apps/kira-space/internal/mcpauth/token.go:1 (4 lines): package doc, token format and storage split.
- apps/kira-space/internal/mcpauth/token.go:104 (5 lines): security model, plaintext helper mirror exception.
- apps/kira-space/internal/mcpauth/token.go:129 (3 lines): atomic write invariant, why rename.
- apps/kira-space/internal/mcpauth/token.go:173 (3 lines): remint policy, when a token may be replaced.
- apps/kira-space/internal/openedfiles/openedfiles.go:190 (3 lines): window locking rules, why deliver runs outside mu.
- apps/kira-space/internal/openedfiles/openedfiles.go:246 (3 lines): security model, why the extension filter is enough.
- apps/kira-space/internal/page/chunk.go:1 (4 lines): package doc, wire format and zero-copy vectors.
- apps/kira-space/internal/page/chunk.go:28 (11 lines): format spec, chunk layout and NULL encoding.
- apps/kira-space/internal/page/encode.go:196 (3 lines): encoding trick, unsafe fast path and length patch.
- apps/kira-space/internal/page/scratch.go:35 (3 lines): boundary algorithm, why the loop backs off at most 3 bytes.
- apps/kira-space/internal/datagrip/errors.go:31 (4 lines): doc plus the machine-read nolint directive.
- apps/kira-space/internal/connections/resolve.go:37 (3 lines): secret handling, never over IPC and empty-password rule.
- apps/kira-space/internal/connections/uri.go:130 (5 lines): heuristic rules, what makes a URI password ambiguous.
- apps/kira-space/internal/connfiles/file.go:1 (4 lines): package doc, files as source of truth and secret split.
- apps/kira-space/internal/postman/body.go:175 (3 lines): security model, why an imported file src never becomes a sendable Path.
- apps/kira-space/internal/postman/collection.go:1 (4 lines): package doc, verbatim origin invariant behind lossless export.
- apps/kira-space/internal/postman/write.go:1 (3 lines): file doc, the import-compare-else-build rule.
- apps/kira-space/internal/grpcclient/call.go:67 (3 lines): security model, why a syntax error keeps only its position.
- apps/kira-space/internal/grpcclient/errors.go:5 (3 lines): why the codes are not adapters.ErrorCode, UI reconnect gate.
- apps/kira-space/internal/httpclient/body.go:119 (3 lines): encoder choice, key order and + for space.
- apps/kira-space/internal/httpclient/body.go:264 (3 lines): streaming invariants, shrunk and grown file handling.
- apps/kira-space/internal/httpclient/options.go:162 (3 lines): security model, why headers are stripped against via[0].
- apps/kira-space/internal/apivars/transforms.go:14 (3 lines): parity-spec constraint, transformNames must stay a one-entry-per-line map literal.
- apps/kira-space/internal/apivars/transforms.go:38 (3 lines): TS/Go parity, forgiving-base64 rules and the "YQ=" divergence.
- apps/kira-space/internal/apifiles/lifecycle.go:283 (3 lines): cross-file move order, copy then re-point then cut.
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
- apps/kira-space/internal/flows/adeflow: adhoc_test.go, agentmultiworktree_test.go, agentsdoc_test.go, agentwork_test.go, archive_safety_test.go, archived_test.go, artifactsopen_test.go, automation_test.go, base_test.go, board_scale_test.go, boardfacts_test.go, branching_test.go, brfixture_test.go, capturereview_test.go, claude_missing_test.go, colorslots_test.go, dbaudit_test.go, dbmcpstep_test.go, detailsautoupdate_test.go, detailsfiles_test.go, detailslinks_test.go, detailslist_test.go, detailsopen_test.go, detailsrules_test.go, detailswatch_test.go, discardtoken_test.go, doc.go, env_test.go, flatsteps_test.go, folders_hidden_test.go, forcepush_test.go, foundlinks_test.go, gitexec_test.go, gitexecsandbox_test.go, gitexecstop_test.go, handover_test.go, helpers_test.go, hostlink_test.go, ids_test.go, lifecycle_test.go, llmprompts_test.go, merged_test.go, multiworktree_test.go, notes_test.go, opslog_test.go, outcome_test.go, panelforward_test.go, prglyph_test.go, proofchain_test.go, queue_test.go, ramprobe_test.go, readablenames_test.go, rebase_test.go, reporequired_test.go, reposcript_test.go, repoupdating_test.go, resume_test.go, returnlimit_test.go, review_removed_test.go, review_rereview_test.go, review_sync_test.go, review_test.go, review_uncommitted_test.go, review_working_review_test.go, review_working_test.go, reviewconvert_test.go, reviewforeign_test.go, reviewstep_test.go, routing_test.go, runs_test.go, sandbox_test.go, schedule_test.go, script_reuse_test.go, services_test.go, sessionrestore_test.go, sessions_test.go, sessionstatus_test.go, shelf_test.go, spaceops_test.go, stagesettings_test.go, statefile_test.go, stateyaml_test.go, statuses_test.go, stepagent_test.go, steplibrary_test.go, taskbranches_test.go, taskfiles_test.go, taskfiles_window_test.go, taskpanel_test.go, toolnames_test.go, trackedupdates_test.go, twowindows_test.go, workflow_editor_test.go, workflowfiles_test.go, worktreeremove_test.go
- apps/kira-space/internal/flows/agentflow: doc.go
- apps/kira-space/internal/flows/apiflow: agentaccess_test.go, configfiles_test.go, doc.go, helpers_test.go, history_test.go, lifecycle_test.go, tabclose_test.go, traces_test.go, twowindows_test.go, variables_form_test.go, variables_matrix_test.go, variables_test.go
- apps/kira-space/internal/flows/appflow: appinfo_test.go, clitools_test.go, doc.go, filehandlers_test.go, helpers_test.go, keepawake_test.go, layout_test.go, metrics_test.go, ops_test.go, quit_test.go, settings_legacy_test.go, settings_test.go, settingsops_test.go, studioerrors_test.go, update_test.go, window_test.go
- apps/kira-space/internal/flows/captureflow: capture_test.go, doc.go
- apps/kira-space/internal/flows/claudeflow: doc.go, helpers_test.go, hermetic_test.go
- apps/kira-space/internal/flows/configflow: doc.go, secretref_test.go
- apps/kira-space/internal/flows/configsyncflow: configsync_test.go, doc.go, repos_test.go, repos_watch_test.go
- apps/kira-space/internal/flows/coverage: coverage_test.go
- apps/kira-space/internal/flows/dbflow: connection_form_test.go, connection_lifecycle_test.go, connection_secrets_test.go, connfiles_test.go, console_delimiter_test.go, console_explain_test.go, console_large_test.go, console_mongo_test.go, console_mysql_test.go, console_redis_test.go, console_txstate_test.go, definition_ddl_test.go, doc.go, document_test.go, grid_clipboard_test.go, grid_faults_test.go, grid_filter_value_test.go, grid_mutate_pg_test.go, grid_mutate_test.go, grid_paging_test.go, grid_paste_test.go, grid_types_test.go, helpers_test.go, kafka_browse_test.go, kafka_produce_test.go, order_test.go, postgres_test.go, preconnect_test.go, readonly_test.go, redis_edit_test.go, s3_object_test.go, s3_transfer_test.go, saved_query_conflict_test.go, second_client_test.go, sqlite_test.go, sqs_test.go
- apps/kira-space/internal/flows/dbmcpflow: approvals_helpers_test.go, approvals_test.go, browse_paging_test.go, browse_test.go, confirm_test.go, doc.go, e2e_approvals_sessions_test.go, e2e_concurrency_test.go, e2e_cross_mcp_test.go, e2e_db_params_test.go, e2e_db_select_chain_test.go, e2e_deny_timeout_test.go, e2e_exec_kept_test.go, e2e_exec_kube_test.go, e2e_exec_redirect_review_test.go, e2e_exec_review_chain_test.go, e2e_exec_secret_test.go, e2e_exec_settings_test.go, e2e_exec_util_test.go, e2e_exec_vars_test.go, e2e_held_writes_db_test.go, e2e_held_writes_exec_test.go, e2e_kept_expiry_test.go, e2e_mask_echo_test.go, e2e_review_request_test.go, e2e_seams_test.go, e2e_select_failures_db_test.go, e2e_settings_db_test.go, e2e_user_value_test.go, engine_browse_test.go, engine_expensive_test.go, engine_kept_test.go, engine_masking_test.go, engine_modes_test.go, engine_select_test.go, engine_throttle_test.go, engine_timeout_test.go, exec_cli_test.go, exec_curl_test.go, exec_fixture_test.go, exec_input_test.go, exec_kept_test.go, exec_kube_test.go, exec_restored_test.go, exec_review_cli_test.go, exec_review_test.go, exec_stop_test.go, exec_test.go, exec_view_test.go, exemption_test.go, expensive_test.go, explain_threshold_test.go, focus_test.go, ids_test.go, kept_params_test.go, kept_test.go, llmprompts_test.go, mask_journey_test.go, maskreview_test.go, mcp_test.go, mode_test.go, norace_test.go, opguard_test.go, ops_test.go, prompts_test.go, query_select_test.go, race_test.go, review_test.go, scripts_test.go, tables_test.go, throttle_test.go, timeout_test.go, unreachable_test.go, userinput_test.go
- apps/kira-space/internal/flows/dockerflow: containers_test.go, disk_test.go, doc.go, edit_test.go, errors_test.go, helpers_test.go, restore_test.go, sessionrestore_test.go, streams_test.go
- apps/kira-space/internal/flows/gitflow: blame_test.go, bound_review_test.go, bound_test.go, bound_writes_test.go, complete_test.go, concurrency_test.go, copy_values_test.go, credential_routes_test.go, credential_test.go, detail_test.go, doc.go, errors_test.go, fixture_test.go, graph_plane_test.go, graph_test.go, graphstream_test.go, helpers_test.go, matrix_test.go, misc_test.go, open_test.go, ops_local_test.go, perf_test.go, preflight_test.go, remote_guard_test.go, remote_test.go, review_perf_test.go, worktree_remove_test.go, worktree_state_test.go
- apps/kira-space/internal/flows/githostflow: azure_test.go, doc.go, githublinks_test.go, host_test.go, review_test.go, sync_test.go
- apps/kira-space/internal/flows/grpcflow: call_test.go, describe_test.go, doc.go, helpers_test.go
- apps/kira-space/internal/flows/harnessflow: context_test.go, doc.go, hermetic_test.go, opencode_test.go, port_test.go, provider_test.go, settings_test.go
- apps/kira-space/internal/flows/httpflow: curl_test.go, doc.go, helpers_test.go, redirect_test.go, send_test.go, unresolved_test.go, wire_test.go
- apps/kira-space/internal/flows/journeyflow: ade_task_test.go, crash_test.go, doc.go, firstrun_test.go, helpers_test.go, restart_checklist_test.go, restart_test.go, secret_hygiene_test.go
- apps/kira-space/internal/flows/llmpromptsflow: doc.go, llmprompts_test.go
- apps/kira-space/internal/flows/mobileflow: access_test.go, ade_test.go, approvals_test.go, concurrency_test.go, doc.go, events_test.go, phone_test.go, prompts_test.go, reads_test.go, secrets_test.go, status_test.go, terminal_test.go, writes_test.go
- apps/kira-space/internal/flows/notifyflow: doc.go, helpers_test.go, notify_test.go
- apps/kira-space/internal/flows/promptflow: doc.go, prompts_test.go
- apps/kira-space/internal/flows/proofflow: clip_test.go, doc.go, helpers_test.go, image_test.go, migrate_test.go, proof_test.go, shots_test.go, stale_test.go
- apps/kira-space/internal/flows/repoflow: configform_test.go, doc.go, helpers_test.go, import_test.go, scriptpicker_test.go, scriptref_test.go, services_test.go, sessions_test.go, workspace_test.go
- apps/kira-space/internal/flows/reviewflow: comments_test.go, deleted_test.go, doc.go, helpers_test.go, incremental_test.go, ranged_test.go, removed_test.go, review_test.go, since_test.go
- apps/kira-space/internal/flows/termflow: automation_test.go, doc.go, helpers_test.go, metrics_test.go, restore_test.go, runs_file_test.go, runs_form_test.go, runs_lifecycle_test.go, script_gaps_test.go, script_test.go, secret_test.go, smart_resume_test.go, smart_rules_test.go, smart_test.go, terminal_test.go
- apps/kira-space/internal/flows/usageflow: ade_test.go, doc.go, helpers_test.go, usage_test.go
- apps/kira-space/internal/flows/windowflow: doc.go, studiowindows_test.go, tabmove_test.go, tabs_scope_test.go, termmove_test.go, windows_test.go
- apps/kira-space/internal/apifiles: agentenv.go, changes.go, docs.go, project.go, secrets.go, slug.go
- apps/kira-space/internal/grpcclient: descriptors_invalidation_test.go, reflect_test.go, target_test.go
- apps/kira-space/internal/postman: aliases_test.go, parse_limit_test.go, variables_test.go
- apps/kira-space/internal/connections: input.go, service_test.go, uri_test.go
- apps/kira-space/internal/connfiles: docs.go, errors.go, lifecycle.go, projection.go, validate.go
- apps/kira-space/internal/datagrip: real_test.go
- apps/kira-space/internal/editorlaunch: launch.go, locate.go, start_unix.go, start_windows.go
- apps/kira-space/internal/filehandlers: filehandlers.go, registry_darwin.go, registry_other.go
- apps/kira-space/internal/filetypes: filetypes.go
- apps/kira-space/internal/localauth: localauth_test.go
- apps/kira-space/internal/mcpauth: token_test.go
- apps/kira-space/internal/openedfiles: coalesce.go, coalesce_test.go, terminal.go
- apps/kira-space/internal/page: scratch_test.go
- apps/kira-space/internal/ipcfixture: harness_test.go, kafka_test.go, mariadb_test.go, mysql_test.go, redis_test.go, sqs_test.go, wireid.go
- apps/kira-space/internal/preconnect: signal.go, supervisor_internal_test.go, supervisor_test.go, tail_test.go
- apps/kira-space/internal/tableref: tableref.go
- apps/kira-space/internal/updates: catalog.go, diff.go, snapshot.go
- apps/kira-space/internal/config: env.go, lock_test.go
- apps/kira-space/internal/imageclip: imageclip_darwin.go, imageclip_darwin_test.go, imageclip_other.go, readback_darwin.go
- apps/kira-space/internal/lannet: lannet.go, lannet_darwin.go, lannet_linux.go, lannet_linux_test.go, lannet_other.go
- apps/kira-space/internal/mobileterm: broker.go, broker_test.go, ring_test.go, serve.go, serve_test.go
- apps/kira-space/internal/mobileweb: approvals.go, auth.go, events.go, headers.go, idempotency.go, idempotency_test.go, integration_test.go, lan.go, pairing.go, ratelimit.go, reader.go, rebind_test.go, respond.go, routes.go, routes_test.go, scriptruns.go, static.go, support_test.go, writer.go
