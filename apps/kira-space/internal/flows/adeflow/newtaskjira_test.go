package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

// New-task Jira text: the backend parses it with the same rules as AddLink.
// tests/ui/ade-v2-add.spec.ts sends the same text and shows the same refusal.
func TestCreateTaskJiraLink(t *testing.T) {
	app := wireapp.New(t)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "From link", LinkText: "https://acme.atlassian.net/browse/PAY-77",
	})
	if err != nil {
		t.Fatal(err)
	}
	if j := taskOf(t, board(t, app), task.ID).Jira; j == nil || j.Key != "PAY-77" || j.URL != "https://acme.atlassian.net/browse/PAY-77" {
		t.Fatalf("jira = %+v, want PAY-77 with its link", j)
	}
	for _, text := range []string{"https://ci.example.com/job/BUILD-42", "fix PROJ-1, see PROJ-2", "words"} {
		if _, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Bad", LinkText: text}); err == nil {
			t.Fatalf("LinkText %q created a task, want a refusal", text)
		}
	}
}
