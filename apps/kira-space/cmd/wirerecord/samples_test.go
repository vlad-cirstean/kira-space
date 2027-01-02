package wirerecord

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

func methodArgs(method string) key   { return key{serviceFile(method), method, dirArgs} }
func methodResult(method string) key { return key{serviceFile(method), method, dirResult} }

// samples stands in for the messages no flow test produces.
var samples = map[key]any{
	methodArgs("ApiConfigService.DeleteSecret"): []any{bridge.ApiSecretNameArgs{Name: "apiKey", Owner: "api"}},
	methodResult("ApiConfigService.DeleteSecret"): bridge.ApiConfigView{
		Dir: "<space>/api", EnvironmentsDir: "<space>/environments",
		Files: []bridge.ApiConfigFile{{
			File: "shop.json", Kind: "collection", Path: "<space>/api/shop.json", Name: "Shop",
			Problem: &configfs.ViewProblem{Line: 3, Message: "unexpected end of JSON input"}, LastGood: true,
			Skipped: []apifiles.SkippedView{},
		}},
		Secrets: []bridge.ApiConfigSecret{{Owner: "api", Name: "apiKey", Set: true, Referenced: true}},
		Storage: secrets.Status{Available: true, Backend: "keychain"},
	},
	methodArgs("ResponseHistoryService.Delete"): []any{bridge.ResponseHistoryIDArgs{ID: "<id:1>"}},
	methodResult("TreeService.KeyTypes"):        []string{"string", "hash"},
}
