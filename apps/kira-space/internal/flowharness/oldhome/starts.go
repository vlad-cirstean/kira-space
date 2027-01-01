package oldhome

import (
	"encoding/json"
	"maps"
	"regexp"
	"slices"
	"strings"
)

// startRule is a change the app makes on a start, upgrade or not, or a step in code. Each states
// the rows it may touch as narrowly as the app's own condition; after is the state found, from
// which a rule takes only a value the app could not have chosen otherwise, such as a new time.
type startRule struct {
	name  string
	apply func(want, after *State)
	// every marks what a start does even when the one before it left nothing to finish.
	every bool
}

const (
	restartNote = "interrupted: Kira Space closed while it ran"
	taskYAML    = "task.yaml"
)

var startRules = []startRule{
	{name: "review-windows", apply: closeReviewWindows},
	{name: "interrupted", apply: interrupted},
	{name: "runner-grants", apply: func(want, _ *State) {
		// No runner holds a session after a restart, so no grant has an owner.
		want.each("runner_grants", func(Row) bool { return false })
	}},
	{name: "task-yaml", apply: dropTaskYAML},
	{name: "task-recover", apply: func(want, _ *State) {
		want.each("task_file_intents", func(Row) bool { return false })
	}},
	{name: "task-mirror", apply: mirrorTasks},
	{name: "conn-hold", apply: writeHolds},
	{name: "git-log", apply: logBackgroundGit, every: true},
	{name: "folder-docs", apply: writeFolderDocs},
	{name: "conflict-watch", apply: trackConflicts, every: true},
	{name: "torn-write", apply: tornWrites, every: true},
}

// adopt copies cols of the row found into want, where the row is there.
func adopt(want Row, after *State, table, key string, cols ...string) {
	t := after.Tables[table]
	if t == nil || t.Rows[key] == nil {
		return
	}
	for _, c := range cols {
		if v, ok := t.Rows[key][c]; ok {
			want[c] = v
		}
	}
}

// later takes the time found when it is not before the one wanted.
func later(want Row, after *State, table, key, col string) {
	if t := after.Tables[table]; t != nil && t.Rows[key] != nil && number(t.Rows[key][col]) >= number(want[col]) {
		adopt(want, after, table, key, col)
	}
}

func rows(s *State, table string) map[string]Row {
	if t := s.Tables[table]; t != nil {
		return t.Rows
	}
	return nil
}

func closeReviewWindows(want, _ *State) {
	gone := map[string]bool{}
	want.each("windows", func(r Row) bool {
		if r["mode"] != "review" {
			return true
		}
		gone[r["key"]] = true
		return false
	})
	want.each("tabs", func(r Row) bool { return !gone[r["window_key"]] })
	want.each("ade_review_windows", func(r Row) bool { return !gone[r["window_key"]] })
}

// interrupted ends what was running when the app last stopped.
func interrupted(want, after *State) {
	for key, r := range rows(want, "ade_sessions") {
		if r["state"] == "running" {
			r["state"] = "stopped"
			later(r, after, "ade_sessions", key, "last_active_at")
		}
	}
	for key, r := range rows(want, "ade_worktree_setup") {
		if r["state"] == "running" {
			r["state"], r["note"] = "failed", restartNote
			adopt(r, after, "ade_worktree_setup", key, "finished_at")
		}
	}
	for key, r := range rows(want, "script_runs") {
		if r["state"] == "running" {
			r["state"] = "failed"
			r["outcome_json"] = rewrote([]byte(`{"reason":"` + restartNote + `","reported":false,"source":"restart","status":"failed"}`))
			adopt(r, after, "script_runs", key, "finished_at")
		}
	}
	for _, r := range rows(want, "op_log") {
		if r["status"] == "running" {
			r["status"], r["error"] = "error", "Kira Space quit while this ran."
		}
	}
}

func dropTaskYAML(want, _ *State) {
	want.each("task_files", func(r Row) bool { return r["rel_path"] != taskYAML })
	maps.DeleteFunc(want.Files, func(name, _ string) bool {
		return strings.HasPrefix(name, "tasks/") && strings.HasSuffix(name, "/"+taskYAML) && strings.Count(name, "/") == 2
	})
}

var handoverNote = regexp.MustCompile(`^notes/\d{8}T\d{6}-[^/]+\.md$`)

// mirrorTasks allows the start's rewrite of each live task's README.md and links.yaml, and the note
// file of a handover that had none. A rewritten row must match the file on disk.
func mirrorTasks(want, after *State) {
	live := map[string]bool{}
	for _, r := range rows(want, "ade_tasks") {
		if r["archived_at"] == "NULL" {
			live[r["id"]] = true
		}
	}
	// written takes the row the app wrote for a file, when its hashes are those of the file.
	written := func(task, rel string) bool {
		name := "tasks/" + task + "/" + rel
		sum, found := after.Files[name], rows(after, "task_files")[task+"|"+rel]
		if found == nil || sum == "" || found["sha256"] != sum || found["accepted_sha256"] != sum || found["accepted_by"] != "kira" {
			return false
		}
		old := rows(want, "task_files")[task+"|"+rel]
		if old == nil {
			want.Tables["task_files"].Rows[task+"|"+rel] = maps.Clone(found)
		} else {
			adopt(old, after, "task_files", task+"|"+rel, "sha256", "accepted_sha256", "accepted_by", "accepted_at", "size", "version")
		}
		want.Files[name] = sum
		return true
	}
	for _, key := range slices.Sorted(maps.Keys(rows(want, "task_files"))) {
		r := rows(want, "task_files")[key]
		if live[r["task_id"]] && (r["rel_path"] == "README.md" || r["rel_path"] == "links.yaml") {
			written(r["task_id"], r["rel_path"])
		}
	}
	for key, r := range rows(want, "ade_task_handovers") {
		found := rows(after, "ade_task_handovers")[key]
		if r["rel_path"] != "" || !live[r["task_id"]] || found == nil || !handoverNote.MatchString(found["rel_path"]) {
			continue
		}
		if written(r["task_id"], found["rel_path"]) {
			r["rel_path"] = found["rel_path"]
		}
	}
}

// writeHolds writes a pending query hold into the connection's file: its modes read back as the
// step set them, and the notice is owed.
func writeHolds(want, after *State) {
	held := map[string]bool{}
	for key, r := range rows(want, "connections") {
		if r["mcp_queries_hold"] != "1" || r["stem"] == "" || r["stem"] == "NULL" {
			continue
		}
		cfg := jsonObject(r["config_json"])
		mcp, _ := cfg["mcp"].(map[string]any)
		if mcp == nil {
			continue
		}
		mcp["read"], mcp["write"], mcp["ddl"] = "deny", "deny", "deny"
		if r["mcp_masked_mode"] != "inherit" {
			mcp["masked"] = r["mcp_masked_mode"]
		}
		b, _ := json.Marshal(cfg)
		r["config_json"], r["mcp_queries_hold"] = rewrote(b), "2"
		later(r, after, "connections", key, "updated_at")
		held[r["id"]] = true
		name := "config/connections/" + plain(r["stem"]) + ".yaml"
		if sum, ok := after.Files[name]; ok && want.Files[name] != "" {
			want.Files[name] = sum
		}
	}
	// The file's load writes its mask rules again.
	for key, r := range rows(want, "connection_mask_rules") {
		if held[r["connection_id"]] {
			later(r, after, "connection_mask_rules", key, "updated_at")
		}
	}
}

// logBackgroundGit allows the log rows of the git commands a start runs by itself.
func logBackgroundGit(want, after *State) {
	t := want.Tables["op_log"]
	if t == nil {
		return
	}
	for key, r := range rows(after, "op_log") {
		if t.Rows[key] == nil && r["category"] == "git" && r["background"] == "1" {
			t.Rows[key] = maps.Clone(r)
		}
	}
}

// writeFolderDocs allows a config folder's generated AGENTS.md.
func writeFolderDocs(want, after *State) {
	for name, sum := range after.Files {
		if strings.HasPrefix(name, "config/") && strings.HasSuffix(name, "/AGENTS.md") {
			want.Files[name] = sum
		}
	}
}

// trackConflicts allows the watcher's first observation of each named live branch, which a start
// may or may not reach before the quit.
func trackConflicts(want, after *State) {
	t := want.Tables["ade_tracked_items"]
	if t == nil {
		return
	}
	for _, br := range rows(want, "ade_task_branches") {
		key := br["task_id"] + "|rebase:" + br["id"]
		if found := rows(after, "ade_tracked_items")[key]; found != nil && t.Rows[key] == nil && br["name"] != "" && br["archived_at"] == "NULL" {
			t.Rows[key] = maps.Clone(found)
		}
	}
}

var tempName = regexp.MustCompile(`(^|/)\.[^/]+\d{6,}$`)

// tornWrites allows the temporary file an atomic write leaves when the process dies inside it.
func tornWrites(want, after *State) {
	for name, sum := range after.Files {
		if _, had := want.Files[name]; !had && tempName.MatchString(name) {
			want.Files[name] = sum
		}
	}
}
