package oldhome

import (
	"encoding/json"
	"maps"
	"strings"
)

// Step is one upgrade step: what it makes of the old rows, written by hand from the list of steps,
// never by running the step's own SQL.
type Step struct {
	// ID is the schema version of a .sql step of DB, or a name of a step in code.
	ID      string
	DB      string
	Version int
	Apply   func(*State)
}

// The step that moves the block's rows to data.db, and the version that file then has.
const (
	dataStep    = 156
	dataVersion = 1
)

const heldTaskFile = "a held edit was dropped by the update: write the file again"

// SQLSteps are the .sql steps, in order. All go at the next minor version.
var SQLSteps = []Step{
	{ID: "141", DB: "kira.db", Version: 141, Apply: func(s *State) {
		s.each("ade_task_branches", func(r Row) bool {
			if r["archived_at"] == "NULL" && r["base"] == "" && r["base_branch_id"] == "" && r["base_pending_from"] == "" {
				r["base_inferred"] = "1"
			}
			return true
		})
	}},
	{ID: "142", DB: "kira.db", Version: 142, Apply: func(s *State) {
		delete(s.Tables, "task_files_migration")
		s.drop("ade_task_branches", "recount_commits")
	}},
	{ID: "143", DB: "kira.db", Version: 143, Apply: func(s *State) {
		s.without("settings", "key", "agent.reviewDetailsEdits", "agent.rejectStaleDrafts")
		s.each("task_files", func(r Row) bool {
			if r["review"] == "pending" {
				r["review"], r["problem"] = "invalid", heldTaskFile
			}
			return true
		})
		gone := map[[2]string]bool{}
		s.each("proof_revisions", func(r Row) bool {
			if r["state"] != "pending" {
				return true
			}
			gone[[2]string{r["session_id"], r["rev"]}] = true
			return false
		})
		for _, table := range []string{"proof_steps", "proof_view_state"} {
			s.each(table, func(r Row) bool { return !gone[[2]string{r["session_id"], r["rev"]}] })
		}
		s.each("proof_sessions", func(r Row) bool {
			r["pending_rev"] = "NULL"
			return true
		})
		s.each("ade_task_events", func(r Row) bool {
			switch r["kind"] {
			case "auto.undo":
				return false
			case "auto.accept":
				return jsonField(r["data"], "cause") == "task.create"
			}
			return true
		})
	}},
	// An index only.
	{ID: "144", DB: "kira.db", Version: 144, Apply: func(*State) {}},
	{ID: "145", DB: "kira.db", Version: 145, Apply: func(s *State) {
		s.add("ade_sessions", Row{"last_message": "", "last_message_at": "0", "last_message_sub": "0"})
	}},
	{ID: "146", DB: "kira.db", Version: 146, Apply: func(s *State) {
		s.without("settings", "key", "tracking.changeRequest", "tracking.branch")
		s.each("ade_tracked_items", func(r Row) bool { return r["kind"] == "changeRequest" })
		s.drop("ade_tracked_items", "seen_json", "seen_at", "changed_at", "observed_at", "kind")
	}},
	{ID: "147", DB: "kira.db", Version: 147, Apply: func(s *State) {
		s.drop("git_host_change_requests", "comment_count", "assignees")
	}},
	{ID: "148", DB: "kira.db", Version: 148, Apply: func(s *State) {
		s.add("git_host_change_requests", Row{"comment_count": "NULL", "review_count": "NULL"})
	}},
	{ID: "149", DB: "kira.db", Version: 149, Apply: func(s *State) {
		s.without("settings", "key", "agent.reviewTaskWrites")
	}},
	{ID: "150", DB: "kira.db", Version: 150, Apply: applyTemp},
	{ID: "151", DB: "kira.db", Version: 151, Apply: func(s *State) {
		s.each("ade_sessions", func(r Row) bool {
			if r["last_message_sub"] == "1" {
				r["last_message"], r["last_message_at"] = "", "0"
			}
			return true
		})
		s.drop("ade_sessions", "last_message_sub")
	}},
	{ID: "152", DB: "kira.db", Version: 152, Apply: func(s *State) {
		s.add("connections", Row{"mcp_held": "0"})
	}},
	{ID: "153", DB: "kira.db", Version: 153, Apply: applyHold},
	{ID: "154", DB: "kira.db", Version: 154, Apply: func(s *State) {
		s.each("ade_task_events", func(r Row) bool {
			if r["kind"] != "waiting.set" && r["kind"] != "status.set" {
				return true
			}
			data := jsonObject(r["data"])
			waiting, ok := data["waitingOn"]
			if !ok || waiting == nil {
				waiting = ""
			}
			delete(data, "waitingOn")
			data["text"] = waiting
			b, _ := json.Marshal(data)
			r["kind"], r["data"] = "status.set", rewrote(b)
			return true
		})
	}},
	{ID: "155", DB: "kira.db", Version: 155, Apply: func(s *State) {
		s.add("ade_task_events", Row{"sent_at": "NULL", "mail_ref": "NULL"})
	}},
	// Rows move between files and none changes: Read takes each table from the file that holds it.
	{ID: "156", DB: "kira.db", Version: dataStep, Apply: func(*State) {}},
	{ID: "9", DB: "review.db", Version: 9, Apply: applyReplies},
}

// applyTemp marks an agent branch made beside an earlier live branch of its task and repo.
func applyTemp(s *State) {
	t := s.Tables["ade_task_branches"]
	if t == nil {
		return
	}
	earlier := func(r Row) bool {
		for _, o := range t.Rows {
			if o["task_id"] == r["task_id"] && o["code_repo_id"] == r["code_repo_id"] && o["archived_at"] == "NULL" &&
				number(o["position"]) < number(r["position"]) {
				return true
			}
		}
		return false
	}
	for _, r := range t.Rows {
		r["temp"] = "0"
		if r["origin"] == "agent" && r["archived_at"] == "NULL" && earlier(r) {
			r["temp"] = "1"
		}
	}
}

// applyHold turns MCP off, or its query modes, where the parsers that bounded them are gone.
func applyHold(s *State) {
	masked := map[string]bool{}
	if t := s.Tables["connection_mask_rules"]; t != nil {
		for _, r := range t.Rows {
			masked[r["connection_id"]] = true
		}
	}
	s.add("connections", Row{"mcp_queries_hold": "0"})
	s.each("connections", func(r Row) bool {
		switch r["kind"] {
		case "redis", "s3", "kafka", "sqs":
			if r["mcp_enabled"] == "1" && masked[r["id"]] {
				r["mcp_enabled"], r["mcp_held"] = "0", "1"
			}
		case "postgres", "mysql", "mariadb", "sqlite", "clickhouse", "mongodb":
			on := r["mcp_read_mode"] != "deny" || r["mcp_write_mode"] != "deny" || r["mcp_ddl_mode"] != "deny"
			restricted := r["mcp_tables_json"] != "NULL" || r["mask_review_on"] == "1" || masked[r["id"]]
			if !on || !restricted {
				return true
			}
			if r["mcp_masked_mode"] == "inherit" && (r["kind"] != "mongodb" || !masked[r["id"]]) {
				r["mcp_masked_mode"] = r["mcp_read_mode"]
			}
			r["mcp_read_mode"], r["mcp_write_mode"], r["mcp_ddl_mode"], r["mcp_queries_hold"] = "deny", "deny", "deny", "1"
		}
		return true
	})
}

// applyReplies moves each comment's one reply to its own table.
func applyReplies(s *State) {
	comments := s.Tables["review_comment"]
	if comments == nil {
		return
	}
	replies := s.Tables["review_comment_reply"]
	if replies == nil {
		replies = &Table{DB: comments.DB, Rows: map[string]Row{}}
		s.Tables["review_comment_reply"] = replies
	}
	for id, r := range comments.Rows {
		if r["reply"] != "" {
			at := r["replied_at"]
			if at == "NULL" {
				at = r["created_at"]
			}
			replies.Rows[id] = Row{"id": r["id"], "comment_id": r["id"], "author": "agent", "body": r["reply"], "created_at": at}
		}
	}
	s.drop("review_comment", "reply", "replied_at")
}

// each calls keep for every row of table, removing those it refuses.
func (s *State) each(table string, keep func(Row) bool) {
	if t := s.Tables[table]; t != nil {
		maps.DeleteFunc(t.Rows, func(_ string, r Row) bool { return !keep(r) })
	}
}

func (s *State) without(table, col string, values ...string) {
	s.each(table, func(r Row) bool {
		for _, v := range values {
			if r[col] == v {
				return false
			}
		}
		return true
	})
}

func (s *State) add(table string, cols Row) {
	s.each(table, func(r Row) bool {
		maps.Copy(r, cols)
		return true
	})
}

func (s *State) drop(table string, cols ...string) {
	s.each(table, func(r Row) bool {
		for _, c := range cols {
			delete(r, c)
		}
		return true
	})
}

func jsonObject(s string) map[string]any {
	out := map[string]any{}
	_ = json.Unmarshal([]byte(strings.TrimPrefix(s, asJSON)), &out)
	return out
}

func jsonField(doc, name string) string {
	v, _ := jsonObject(doc)[name].(string)
	return v
}

// UnchangedSteps lists the .sql steps still to run on old that change none of its rows, apart from
// an index-only step and the move: a home must hold a row for each.
func UnchangedSteps(old *State) []string {
	_, changed := Expect(old, Latest())
	var out []string
	for _, step := range SQLSteps {
		if n, ran := changed[step.ID]; ran && n == 0 && step.ID != "144" && step.Version != dataStep {
			out = append(out, step.ID)
		}
	}
	return out
}
