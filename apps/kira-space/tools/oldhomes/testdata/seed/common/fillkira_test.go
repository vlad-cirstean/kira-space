package seedhome_test

import (
	"encoding/json"
	"fmt"
	"strings"
)

func js(v any) string {
	b, _ := json.Marshal(v)
	return string(b)
}

// fillKira adds, by plain SQL, the rows no call of the seed makes, and the old forms each upgrade
// step changes. A home gets the form its own version wrote.
func fillKira(f *filler, taskIDs []string) {
	f.t.Helper()
	now, day := f.now, int64(86_400_000)
	old := func(v int) bool { return f.version < v }
	task, follow, done := taskIDs[0], taskIDs[1], taskIDs[2]
	app := f.one(`SELECT id FROM code_repos WHERE name = 'sample-app'`)
	lib := f.one(`SELECT id FROM code_repos WHERE name = 'sample-lib'`)
	conn := f.one(`SELECT id FROM connections WHERE name = 'Sample SQLite'`)
	item := f.one(`SELECT id FROM api_items WHERE kind = 'request' LIMIT 1`)
	f.exec(`UPDATE ade_tasks SET archived_at = ? WHERE id = ?`, now-day, done)

	// Settings of releases that still had them.
	setting := func(key, value string) {
		f.exec(`INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)`, key, value)
		f.bySQL["settings"] = true
	}
	if old(143) {
		setting("agent.reviewDetailsEdits", "true")
		setting("agent.rejectStaleDrafts", "true")
	}
	if old(146) {
		setting("tracking.changeRequest", "true")
		setting("tracking.branch", "true")
	}
	if old(149) {
		setting("agent.reviewTaskWrites", "true")
	}
	f.insert("ui_layout", row{"key": "sample.panel", "value": "320"})
	f.insert("windows", row{"key": "window-sample", "sort_order": 40, "mode": "git", "bounds_json": `{"x":0,"y":0,"width":1200,"height":800}`})
	f.insert("windows", row{"key": "window-review", "sort_order": 41, "mode": "review"})
	f.insert("tabs", row{"id": "tab-sample", "window_key": "window-sample", "connection_id": conn, "sort_order": 0, "active": 1,
		"kind": "data", "path": "main/people", "state_json": "{}"})
	f.insert("file_handler_previous", row{"ext": "sql", "app_path": "/Applications/Sample Editor.app", "bundle_id": "test.example.editor", "saved_at": now - day})
	f.insert("mobile_devices", row{"id": "device-sample", "label": "Sample phone", "user_agent": "Sample Browser", "token_hash": []byte("sample-hash"),
		"token_salt": []byte("sample-salt"), "created_at": now - day, "last_seen_at": now - day/2, "last_ip": "192.0.2.10", "can_write": 1, "expires_at": now + 30*day})
	f.insert("mobile_trusted_network", row{"id": 1, "subnet": "192.0.2.0/24", "router_ip": "192.0.2.1", "router_mac": "02:00:00:00:00:02",
		"interface": "en0", "trusted_at": now - day})

	f.insert("connection_filter_history", row{"id": "filter-sample", "connection_id": conn, "path": "main/people", "used_at": now - day,
		"where_text": "id > 1", "order_by_json": `[{"column":"id","direction":"asc"}]`})
	f.insert("connection_metadata_cache", row{"connection_id": conn, "path": "main", "kind": "tables", "fetched_at": now - day,
		"etag": "sample", "payload_json": `["people"]`})
	for i, st := range []string{"ok", "running"} {
		f.insert("op_log", row{"id": fmt.Sprintf("op-%d", i), "started_ms": now - day/24 + int64(i), "duration_ms": 12, "category": "git",
			"kind": "git.fetch", "status": st, "module": "git", "trigger_": "user", "source": "user", "subject": "Sample", "repo_root": "@KIRA_ROOT@/work/sample-app",
			"repo_name": "sample-app", "task_id": task, "parent_id": "", "steps_json": "[]"})
	}
	f.insert("api_variable_history", row{"id": "varhist-sample", "variable_id": f.one(`SELECT id FROM api_variables WHERE is_secret = 0 LIMIT 1`),
		"is_secret": 0, "recorded_at": now - day, "value": "https://old.example.test"})
	// A history of a saved request, and one of an open scratch tab.
	for i, id := range []any{item, nil} {
		f.insert("api_response_history", row{"id": fmt.Sprintf("response-%d", i), "item_id": id, "tab_id": "tab-sample", "sent_at": now - day,
			"status": 200, "elapsed_ms": 31, "body_bytes": 2, "stored_bytes": 2, "method": "GET", "url": "https://api.example.test/things",
			"status_text": "OK", "snapshot_json": `{"body":"{}"}`})
	}
	f.insert("api_grpc_history", row{"id": "grpc-sample", "item_id": item, "tab_id": "tab-gone", "called_at": now - day, "streaming": "unary",
		"code": 0, "elapsed_ms": 7, "message_count": 1, "message_bytes": 2, "stored_bytes": 2, "target": "api.example.test:443",
		"method": "sample.Things/List", "code_name": "OK", "snapshot_json": "{}"})

	// Branches: one with no chosen base, one with a base, a user branch and two agent branches of
	// one task and repo.
	branch := func(id, taskID, repo, name, origin string, position int, extra row) {
		r := row{"id": id, "task_id": taskID, "code_repo_id": repo, "kind": "mine", "origin": origin, "position": position,
			"added_at": now - day, "name": name, "base_inferred": 1, "recount_commits": 2, "temp": 0}
		if old(141) {
			r["base_inferred"] = 0
		}
		for k, v := range extra {
			r[k] = v
		}
		f.insert("ade_task_branches", r)
	}
	branch("branch-nobase", follow, lib, "sample/no-base", "", 10, nil)
	branch("branch-based", follow, lib, "sample/based", "", 11, row{"base": "main", "base_inferred": 0})
	branch("branch-agent-1", task, lib, "sample/agent-one", "agent", 20, nil)
	temp := 1
	if old(150) {
		temp = 0
	}
	branch("branch-agent-2", task, lib, "sample/agent-two", "agent", 21, row{"temp": temp, "cr_number": 7, "cr_title": "Sample change",
		"cr_state": "open", "cr_url": "https://code.example.test/sample/app/pull/7"})
	// An archived task's review snapshot with the single reply of earlier releases.
	branch("branch-archived", done, app, "sample/archived", "", 30, row{"archived_at": now - day, "review_comments": js([]map[string]any{{
		"id": "old-comment", "path": "a.txt", "start": 1, "end": 1, "body": "Old remark", "anchorSha": strings.Repeat("a", 40),
		"anchorBlobOid": strings.Repeat("b", 40), "kind": "change", "state": "addressed", "createdAt": now - 2*day,
		"reply": "Old answer", "repliedAt": now - day}})})

	f.insert("ade_branch_marks", row{"branch_id": "branch-based", "kind": "env", "name": "staging", "merged_tip": strings.Repeat("c", 40), "recorded": 1, "updated_at": now - day})
	f.insert("ade_worktree_setup", row{"branch_id": "branch-based", "state": "running", "started_at": now - day, "note": ""})
	f.insert("ade_worktree_setup", row{"branch_id": "branch-nobase", "state": "ready", "started_at": now - day, "finished_at": now - day + 100, "exit_code": 0})
	f.insert("ade_review_windows", row{"window_key": "window-review", "task_id": follow, "branch_id": "branch-based", "created_at": now - day})
	f.insert("ade_repo_config", row{"code_repo_id": app, "source": "added"})
	f.insert("ade_folders", row{"path": "@KIRA_ROOT@/work", "watch": 0, "hidden": 0})
	f.insert("ade_env_state", row{"code_repo_id": app, "env": "staging", "sha": strings.Repeat("d", 40), "checked_at": now - day})
	f.exec(`DELETE FROM ade_task_plan WHERE task_id = ?`, follow)
	f.insert("ade_task_plan", row{"task_id": follow, "position": 5, "backlog": 1})

	session := func(id string, state string, extra row) {
		r := row{"id": id, "task_id": task, "state": state, "started_at": now - day, "last_active_at": now - day/2, "branch_id": "branch-based",
			"agent_session_id": "agent-" + id, "cwd": "@KIRA_ROOT@/work/sample-app", "name": "Sample session", "model": "sample-model",
			"last_tool": "Read", "last_tool_at": now - day/2, "last_message": "Done with the sample", "last_message_at": now - day/2, "last_message_sub": 0}
		for k, v := range extra {
			r[k] = v
		}
		f.insert("ade_sessions", r)
	}
	session("session-main", "stopped", nil)
	session("session-running", "running", nil)
	if old(151) {
		session("session-sub", "stopped", row{"last_message": "Subagent text", "last_message_sub": 1})
	} else {
		session("session-sub", "stopped", row{"last_message": "", "last_message_at": 0})
	}
	f.insert("ade_session_sandbox", row{"session_id": "session-main", "access": "write", "enforced": 1, "policy_json": "{}", "denials_json": "[]"})

	event := func(id, kind, role string, data map[string]any, extra row) {
		r := row{"id": id, "task_id": task, "at": now - day, "kind": kind, "actor_role": role, "actor_session": "session-main",
			"actor_name": "Sample agent", "data": js(data)}
		for k, v := range extra {
			r[k] = v
		}
		f.insert("ade_task_events", r)
	}
	if old(143) {
		event("event-undo", "auto.undo", "agent", map[string]any{}, nil)
		event("event-accept-file", "auto.accept", "agent", map[string]any{"cause": "file.write"}, nil)
	}
	event("event-accept-create", "auto.accept", "agent", map[string]any{"cause": "task.create"}, nil)
	if old(154) {
		event("event-waiting", "waiting.set", "agent", map[string]any{"waitingOn": "Sample answer"}, nil)
		event("event-waiting-empty", "waiting.set", "agent", map[string]any{}, nil)
		event("event-status", "status.set", "agent", map[string]any{"waitingOn": "Sample review"}, nil)
		event("event-status-empty", "status.set", "agent", map[string]any{}, nil)
	} else {
		event("event-status", "status.set", "agent", map[string]any{"text": "Sample status"}, nil)
		event("event-status-step", "status.set", "step", map[string]any{"text": "Sample step status"}, nil)
	}
	event("event-mail", "mail.sent", "user", map[string]any{"text": "Sample message"}, row{"delivered_at": now - day/2, "sent_at": now - day/2, "mail_ref": "ref-sample"})

	f.insert("ade_logs", row{"kind": "run", "id": "log-sample", "task_id": task, "next_seq": 2, "bytes": 7})
	f.insert("ade_log_chunks", row{"kind": "run", "id": "log-sample", "seq": 1, "at": now - day, "stream": "stdout", "text": "sample\n"})
	f.insert("ade_task_artifacts", row{"id": "artifact-sample", "task_id": task, "kind": "link", "source": "user", "created_at": now - day,
		"updated_at": now - day, "title": "Sample page", "url": "https://docs.example.test/page"})
	audit := func(id string, call any, kind string) {
		f.insert("ade_db_audit", row{"id": id, "task_id": task, "call_id": call, "kind": kind, "started_ms": now - day, "ended_ms": now - day + 5,
			"session_id": "session-main", "step_id": "", "run_id": "", "status": "ok", "tool": "run_query", "connection_id": conn,
			"connection_name": "Sample SQLite", "mode": "read", "statement": "SELECT 1", "statement_len": 8})
	}
	audit("audit-call", nil, "call")
	audit("audit-approval", "audit-call", "approval")

	pendingRev := any(nil)
	if old(143) {
		pendingRev = 2
	}
	f.insert("proof_sessions", row{"id": "proof-sample", "state": "open", "current_rev": 1, "pending_rev": pendingRev, "created_at": now - day,
		"updated_at": now - day, "name": "Sample proof", "name_key": "sample proof", "summary": "Invented"})
	revision := func(rev int, state string) {
		f.insert("proof_revisions", row{"session_id": "proof-sample", "rev": rev, "state": state, "created_at": now - day, "name": "Sample proof"})
		f.insert("proof_steps", row{"session_id": "proof-sample", "rev": rev, "ordinal": 0, "view": "markdown", "payload_bytes": 6,
			"description": "Sample step", "payload": []byte("sample")})
	}
	revision(1, "current")
	if old(143) {
		revision(2, "pending")
	}
	f.insert("proof_view_state", row{"session_id": "proof-sample", "rev": 1, "ordinal": 0, "updated_at": now - day, "state": `{"scroll":0}`})
	f.insert("proof_task_links", row{"session_id": "proof-sample", "task_id": task, "source": "user", "linked_at": now - day, "slug": "sample-proof"})

	script := f.one(`SELECT id FROM scripts LIMIT 1`)
	run := func(id, state string, finished any) {
		f.insert("script_runs", row{"id": id, "trigger_kind": "manual", "state": state, "created_at": now - day, "started_at": now - day,
			"finished_at": finished, "script_id": script, "script_name": "Sample script", "task_id": task, "task_title": "Sample task",
			"command": "echo sample", "cwd": "@KIRA_ROOT@/work/sample-app"})
		f.insert("script_run_logs", row{"run_id": id, "seq": 1, "stream": "stdout", "text": "sample\n"})
	}
	run("run-done", "done", now-day+10)
	run("run-running", "running", nil)

	f.insert("git_host_change_requests", row{"repo_key": "code.example.test/sample/app", "number": 7, "updated_at": now - day,
		"synced_at": now - day, "head_ref": "sample/agent-two", "head_owner": "sample", "head_sha": strings.Repeat("e", 40),
		"base_ref": "main", "state": "open", "title": "Sample change", "url": "https://code.example.test/sample/app/pull/7",
		"comment_count": 3, "review_count": 1, "assignees": `["sample"]`})
	f.insert("git_host_sync_state", row{"repo_key": "code.example.test/sample/app", "account": "sample", "backfill_complete": 1, "updated_at": now - day})
	f.insert("docker_restore_engines", row{"engine_id": "engine-sample", "state": "pending", "boot_at": now - day, "detected_at": now - day,
		"updated_at": now - day, "context": "default", "host": "unix:///var/run/docker.sock", "boot_id": "boot-sample"})
	f.insert("docker_restore_containers", row{"engine_id": "engine-sample", "container_id": "0123456789ab", "added_at": now - day,
		"name": "sample-db", "image": "example.test/db:1"})

	f.insert("ade_task_handovers", row{"id": "handover-sample", "task_id": task, "source": "user", "state": "note", "created_at": now - day,
		"updated_at": now - day, "from_step_id": "", "from_step_name": "", "body": "Sample handover"})
	// An edit held for review, which later releases no longer hold.
	if old(143) {
		f.insert("task_files", row{"task_id": task, "rel_path": "notes/held.md", "kind": "note", "size": 4, "version": "v1",
			"sha256": strings.Repeat("f", 64), "review": "pending"})
	}
	f.insert("task_file_intents", row{"task_id": follow, "rel_path": "notes/unfinished.md", "sha256": strings.Repeat("1", 64),
		"writer": "kira", "created_at": now - day})
	f.insert("task_files_migration", row{"task_id": task, "part": "sample", "state": "done", "done_at": now - day, "verify_json": "{}"})
	f.insert("ade_task_found_link_dismissals", row{"task_id": task, "url": "https://docs.example.test/dismissed", "created_at": now - day})
	// The keys the change request watcher keeps; releases before 146 also tracked the branch itself.
	for key, kind := range map[string]string{"cr:branch-agent-2": "changeRequest", "branch:branch-agent-2": "branch"} {
		if kind == "branch" && !old(146) {
			continue
		}
		f.insert("ade_tracked_items", row{"task_id": task, "item_key": key, "kind": kind, "seen_at": now - day,
			"observed_at": now - day, "changed_at": now - day, "seen_json": "{}", "current_json": `{"state":"open"}`})
	}
	f.insert("connection_saved_queries", row{"id": "query-sample", "connection_id": conn, "path": "main/people", "name": "Sample filter",
		"kind": "filter", "pinned": 0, "created_at": now - day, "used_at": now - day, "body": `{"where":"id = 1"}`})

	f.insert("hosts", row{"id": "host-sample", "name": "sample-host", "kind": "docker", "image": `{"ref":"example.test/dev:1"}`,
		"created_at": now - day, "updated_at": now - day})
	f.insert("runner_sessions", row{"session_id": "session-main", "host_id": "", "runner_ver": "0.3.0", "kind": "pty", "owner": "ade", "last_seq": 3})
	f.insert("runner_grants", row{"session_id": "session-main", "kind": "agent", "token_hash": []byte("sample-hash"), "salt": []byte("sample-salt"), "grant_json": "{}"})
	f.insert("host_git_ops", row{"host_id": "host-sample", "op_id": 1, "op": "fetch", "repo_id": "sample", "state": "done", "created_ms": now - day, "done_ms": now - day + 5})

	f.insert("environment_variable_history", row{"id": "envhist-sample", "variable_id": f.one(`SELECT id FROM environment_variables WHERE is_secret = 0 LIMIT 1`),
		"is_secret": 0, "recorded_at": now - day, "value": "https://old.example.test"})
	f.fillConnections()
	f.insert("connection_mask_reviewed", row{"connection_id": "conn-postgres-restricted", "column_ref": "people.name"})
}

// fillConnections adds restricted and free connections of the kinds the seed made none of, with no
// config file.
func (f *filler) fillConnections() {
	f.t.Helper()
	now := f.now
	mode := "allow"
	if f.version >= 153 {
		mode = "deny"
	}
	add := func(kind, name string, masked bool, extra row) {
		id := "conn-" + name
		r := row{"id": id, "name": "Sample " + name, "kind": kind, "mode": "fields", "color": "green", "sort_order": 50,
			"host": "db.example.test", "created_at": now, "updated_at": now, "mcp_enabled": 1, "mcp_read_mode": "allow",
			"mcp_write_mode": "prompt", "mcp_ddl_mode": "deny"}
		for k, v := range extra {
			r[k] = v
		}
		f.insert("connections", r)
		if masked {
			f.insert("connection_mask_rules", row{"id": "mask-" + name, "connection_id": id, "table_name": "people", "column_name": "email",
				"mask_kind": "email", "created_at": now, "updated_at": now})
		}
	}
	held := row{}
	if f.version >= 153 {
		held = row{"mcp_enabled": 0, "mcp_held": 1}
	}
	for _, kind := range []string{"redis", "s3", "kafka", "sqs"} {
		add(kind, kind+"-masked", true, held)
		add(kind, kind+"-free", false, nil)
	}
	restricted := row{"mcp_read_mode": mode, "mcp_write_mode": "deny"}
	if f.version < 153 {
		restricted["mcp_write_mode"] = "prompt"
	}
	for _, kind := range []string{"postgres", "mysql", "mariadb", "sqlite", "clickhouse", "mongodb"} {
		add(kind, kind+"-restricted", true, restricted)
		add(kind, kind+"-open", false, nil)
	}
	add("postgres", "postgres-review", false, row{"mask_review_on": 1, "mcp_read_mode": mode, "mcp_write_mode": "deny"})
	add("mysql", "mysql-tables", false, row{"mcp_tables_json": `["sample.people"]`, "mcp_read_mode": mode, "mcp_write_mode": "deny"})
}
