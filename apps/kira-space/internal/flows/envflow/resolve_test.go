package envflow

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/httpclient"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract environments-resolve: a request reads the environment its collection's binding names
// (active follows the picker, off reads none, a stem pins one); a scratch request follows the
// picker. The renderer substitutes plain variables from the same effective set, so each case sends
// the URL its effective base_url builds and the secret resolves in Go.
func TestEnvironmentsResolve(t *testing.T) {
	app := wireapp.New(t)
	srv := rig.HTTP(t)
	const sc = "environments-resolve"
	const secret = "s3cr3t"

	staging := app.SeedEnvironment(t, "Staging",
		wireapp.APIVar{Name: "base_url", Value: srv.URL + "/staging"},
		wireapp.APIVar{Name: "token", Value: secret, Secret: true})
	prod := app.SeedEnvironment(t, "Prod", wireapp.APIVar{Name: "base_url", Value: srv.URL + "/prod"})
	orders := app.SeedCollectionBound(t, "Orders", wireapp.BindingActive,
		wireapp.APIVar{Name: "base_url", Value: srv.URL + "/default"})
	misc := app.SeedCollectionBound(t, "Misc", wireapp.BindingOff,
		wireapp.APIVar{Name: "base_url", Value: srv.URL + "/default"})
	pinned := app.SeedCollectionBound(t, "Pinned", "staging",
		wireapp.APIVar{Name: "base_url", Value: srv.URL + "/default"})

	// The picker lists the environments with none active, then with Staging active.
	envs, err := app.W.Environments.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "EnvironmentsService.List#none-active", envs)
	if err := app.W.Environments.SetActive(bridge.EnvironmentsIDArgs{ID: staging.ID}); err != nil {
		t.Fatal(err)
	}
	envs, err = app.W.Environments.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "EnvironmentsService.List#staging-active", envs)
	if err := app.W.Environments.SetActive(bridge.EnvironmentsIDArgs{}); err != nil {
		t.Fatal(err)
	}

	tree, err := app.W.Collections.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "CollectionsService.List", tree, flowtest.Replace(srv.URL, "<http>"))

	// request sends GET {{base_url}}/x with the token header, resolving base_url from the effective
	// set as the renderer does.
	request := func(name string, collectionID, environmentID string, withToken bool) (httpclient.Response, error) {
		t.Helper()
		eff, err := app.W.Environments.Effective(bridge.EnvironmentsEffectiveArgs{CollectionID: collectionID, EnvironmentID: environmentID})
		if err != nil {
			t.Fatal(err)
		}
		app.Contract(t, sc, "EnvironmentsService.Effective#"+name, eff, flowtest.Replace(srv.URL, "<http>"))
		var base string
		for _, v := range eff {
			if v.Name == "base_url" {
				base = v.Value
			}
		}
		args := bridge.HttpSendArgs{OpID: ids.NewID(), TabID: "tab-1", Method: "GET", URL: base + "/x",
			CollectionID: collectionID, EnvironmentID: environmentID}
		if withToken {
			args.Headers = []httpclient.Header{{Name: "Authorization", Value: "Bearer {{token}}"}}
		}
		return app.W.Http.Send(t.Context(), args)
	}
	lastPath := func() string {
		reqs := srv.Requests()
		return reqs[len(reqs)-1].Path
	}

	// No environment active: the collection default, and the token has nothing to resolve.
	if _, err := request("none", orders.ID, "", true); testx.AsIpcErr(t, err).Code != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "token") {
		t.Fatalf("send with no environment = %v, want E_BAD_REQUEST naming token", err)
	}
	if _, err := request("none-plain", orders.ID, "", false); err != nil || lastPath() != "/default/x" {
		t.Fatalf("plain send with no environment = %v at %q, want /default/x", err, lastPath())
	}

	// Staging active: its base_url wins over the collection's and the echo receives the secret.
	res, err := request("staging", orders.ID, staging.ID, true)
	if err != nil || lastPath() != "/staging/x" {
		t.Fatalf("send under Staging = %v at %q, want /staging/x", err, lastPath())
	}
	reqs := srv.Requests()
	if got := reqs[len(reqs)-1].Header.Get("Authorization"); got != "Bearer "+secret {
		t.Errorf("the echo received %q, want the resolved secret", got)
	}
	if res.Wire == nil || res.Wire.MaskedSecrets != 1 || strings.Contains(res.Wire.Request, secret) {
		t.Errorf("wire = %+v, want one masked secret and no plaintext in the request head", res.Wire)
	}
	if !strings.Contains(res.Wire.Request, "Authorization: Bearer ") {
		t.Errorf("wire request = %q, want the Authorization header shown masked", res.Wire.Request)
	}

	// Off reads no environment whichever is active.
	if _, err := request("off", misc.ID, staging.ID, false); err != nil || lastPath() != "/default/x" {
		t.Fatalf("send in an off collection = %v at %q, want /default/x", err, lastPath())
	}
	if _, err := request("off-token", misc.ID, staging.ID, true); testx.AsIpcErr(t, err).Code != "E_BAD_REQUEST" {
		t.Fatalf("secret in an off collection = %v, want unresolved", err)
	}

	// A pinned stem reads that environment whichever is active.
	if _, err := request("pinned", pinned.ID, prod.ID, true); err != nil || lastPath() != "/staging/x" {
		t.Fatalf("send in a collection pinned to staging = %v at %q, want /staging/x", err, lastPath())
	}

	// A scratch request has no collection and follows the picker.
	if _, err := request("scratch", "", prod.ID, false); err != nil || lastPath() != "/prod/x" {
		t.Fatalf("scratch send under Prod = %v at %q, want /prod/x", err, lastPath())
	}

	// The picker rebinds a collection: active follows the picker; a bad binding is refused.
	if err := app.W.Collections.SetEnvironment(bridge.CollectionsSetEnvironmentArgs{CollectionID: misc.ID, Binding: "active"}); err != nil {
		t.Fatal(err)
	}
	if _, err := request("rebound", misc.ID, staging.ID, true); err != nil || lastPath() != "/staging/x" {
		t.Fatalf("send after binding active = %v at %q, want /staging/x", err, lastPath())
	}
	if err := app.W.Collections.SetEnvironment(bridge.CollectionsSetEnvironmentArgs{CollectionID: misc.ID, Binding: "bad/stem"}); testx.AsIpcErr(t, err).Code != "E_CONTRACT" {
		t.Fatalf("bad binding = %v, want E_CONTRACT", err)
	}
}
