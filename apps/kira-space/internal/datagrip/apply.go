package datagrip

import (
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// CreatorInput mirrors connections.Input field for field: this package never imports connections,
// so the bridge converts it.
type CreatorInput struct {
	model.ConnectionFields
	Password *string
}

// Creator is Apply's one-method seam onto connections.Service.Create, per-consumer like
// connections.Backend.
type Creator interface {
	Create(CreatorInput) (model.ConnectionSummary, error)
}

// ReportRow is one Report row: Error is a reason code on a password-only failure, else Create's
// message; it crosses the bridge verbatim.
type ReportRow struct {
	UUID             string `json:"uuid"`
	Name             string `json:"name"`
	Created          bool   `json:"created"`
	PasswordImported bool   `json:"passwordImported"`
	Error            string `json:"error,omitempty"`
}

type Report struct {
	Rows []ReportRow `json:"rows"`
}

// Apply re-parses the project, then per selected uuid resolves fields and password and calls
// Create; plaintext never leaves this stack.
func Apply(projectDir string, selectedUUIDs []string, secretsAvailable bool, creator Creator) (Report, error) {
	project, err := ParseProject(projectDir)
	if err != nil {
		return Report{}, err
	}
	selected := make(map[string]bool, len(selectedUUIDs))
	for _, id := range selectedUUIDs {
		selected[id] = true
	}

	// security.xml's PROVIDER is still read so a KEEPASS project gets
	// ReasonCredentialStoreUnsupported, not "not found".
	candidates := discoverCandidates(project.CreatedIn)
	var cfg SecurityConfig
	if len(candidates) > 0 {
		cfg = ReadSecurityXML(candidates[0].Dir)
	}

	report := Report{Rows: []ReportRow{}}
	for _, ds := range project.DataSources {
		if !selected[ds.UUID] {
			continue
		}
		report.Rows = append(report.Rows, applyOne(ds, project.Dir, cfg, secretsAvailable, creator))
	}
	return report, nil
}

func applyOne(ds DataSource, projectDir string, cfg SecurityConfig, secretsAvailable bool, creator Creator) ReportRow {
	name, _ := truncateName(ds.Name)
	row := ReportRow{UUID: ds.UUID, Name: name}

	fields, ok, skipCode, skipDetail := resolveFields(ds, projectDir)
	if !ok {
		row.Error = skipCode
		if skipDetail != "" {
			row.Error = fmt.Sprintf("%s: %s", skipCode, skipDetail)
		}
		return row
	}

	password := fields.Password
	passwordImported := fields.FromURL && password != nil

	if password == nil {
		switch {
		// Checked first: with secret storage unavailable the password is discarded, so a Keychain
		// lookup would only fire a pointless macOS authorization panel.
		case !secretsAvailable:
			row.Error = ReasonSecretStorageUnavailable
		case ds.HasLocal && (ds.SecretStorage == "memory" || ds.SecretStorage == "forget"):
			row.Error = ReasonPasswordNotSaved
		default:
			pw, un, lookupErr := lookupPasswordFn(ds, cfg)
			if lookupErr == nil {
				password = &pw
				passwordImported = true
				if fields.Username == nil && un != "" {
					fields.Username = &un
				}
			} else if re, isRefusal := lookupErr.(*RefusalError); isRefusal {
				row.Error = re.Code
			} else {
				row.Error = lookupErr.Error()
			}
		}
	}

	// Unavailable secret storage is this app's, not DataGrip's: every row still creates, without a
	// password.
	if !secretsAvailable {
		password = nil
		passwordImported = false
		row.Error = ReasonSecretStorageUnavailable
	}

	color := kindAccent[fields.Kind]
	if color == "" {
		color = "none"
	}
	in := CreatorInput{
		ConnectionFields: model.ConnectionFields{
			Name: name, Kind: fields.Kind, Color: color, Mode: "fields",
			Host: fields.Host, Port: fields.Port, Database: fields.Database,
			Username: fields.Username, Options: map[string]any{},
			McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny", McpMaskedMode: "inherit", McpAutoExplain: true,
			McpReview: model.McpReview{Read: "inherit", Write: "inherit", Ddl: "inherit", Masked: "inherit"}, McpStatementTimeoutSec: model.McpStatementTimeoutDefault,
		},
		Password: password,
	}
	if _, createErr := creator.Create(in); createErr != nil {
		row.Error = createErr.Error()
		return row
	}
	row.Created = true
	row.PasswordImported = passwordImported
	return row
}

// lookupPasswordFn is lookupPassword behind a var tests swap to count calls; applyOne's only route
// to a Keychain prompt.
var lookupPasswordFn = lookupPassword

// lookupPassword fetches one credential at Apply; KEEPASS (unreadable) and MEMORY_ONLY/DO_NOT_STORE
// (nothing saved) need different refusals.
func lookupPassword(ds DataSource, cfg SecurityConfig) (password, username string, err error) {
	if cfg.Provider == "KEEPASS" {
		return "", "", &RefusalError{
			Code: ReasonCredentialStoreUnsupported,
			Message: "DataGrip is configured to use its own local password store instead of the system " +
				"keychain, which Kira Space does not support",
		}
	}
	order := LookupOrder(cfg.Provider)
	if len(order) == 0 {
		return "", "", &RefusalError{
			Code:    ReasonPasswordNotSaved,
			Message: "DataGrip is configured not to save passwords",
		}
	}
	return readKeychainPassword(ds.UUID)
}
