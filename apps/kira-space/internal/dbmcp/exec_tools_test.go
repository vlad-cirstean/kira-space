package dbmcp

import "testing"

func TestExecToolHiddenWhileOff(t *testing.T) {
	has := func(on bool) bool {
		s := &Server{cfg: Config{Kube: budgetKube{}, Exec: &ExecConfig{Enabled: func() bool { return on }}}}
		_, list := listTools(t, s)
		for _, tool := range list.Tools {
			if tool.Name == "exec" {
				return true
			}
		}
		return false
	}
	if has(false) {
		t.Fatal("exec is listed while the switch is off")
	}
	if !has(true) {
		t.Fatal("exec is not listed while the switch is on")
	}
}
