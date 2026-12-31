package wireapp_test

import (
	"context"
	"encoding/json"
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakeaz"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// Every host call of the seam table has a fake that takes the product's arguments and answers its
// result type, with no backend needed.
func TestEveryHostCallIsAnswered(t *testing.T) {
	t.Setenv(wireapp.EnvBackend, "empty")
	files := wireapp.NewFakeHandlers()
	app := wireapp.New(t, wireapp.WithFileHandlers(files), wireapp.WithAzure(fakeaz.New()),
		wireapp.WithGitHost(fakehost.New()), wireapp.WithWindowFocus())
	// Arguments the zero value cannot stand for.
	filled := map[string]any{
		testseam.FileHandlersSetDefault: testseam.FileHandlersSetDefaultArgs{AppPath: files.Self().Path},
	}
	for _, m := range testseam.HostCalls {
		args := filled[m.Name]
		if args == nil {
			v := reflect.New(reflect.TypeOf(m.Args)).Elem()
			if v.Kind() == reflect.Struct {
				if provider := v.FieldByName("Provider"); provider.IsValid() {
					provider.SetString(fakehost.ID)
				}
			}
			args = v.Interface()
		}
		raw, err := json.Marshal(args)
		if err != nil {
			t.Fatal(err)
		}
		got, err := wireapp.AnswerHost(app, context.Background(), m.Name, raw)
		if err != nil {
			t.Errorf("%s: %v", m.Name, err)
			continue
		}
		out, err := json.Marshal(got)
		if err != nil {
			t.Fatal(err)
		}
		if err := jsonx.Strict(out, reflect.New(reflect.TypeOf(m.Result)).Interface()); err != nil {
			t.Errorf("%s answers %s: %s", m.Name, out, jsonx.Reason(err))
		}
	}
}
