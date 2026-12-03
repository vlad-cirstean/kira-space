package datagrip

// PasswordOutlook is what a Scan classifies from file reads, before any credential store opens.
type PasswordOutlook string

const (
	OutlookWillAttempt PasswordOutlook = "will-attempt"
	// OutlookNotSaved means DataGrip never wrote a password for this row; not a failure.
	OutlookNotSaved PasswordOutlook = "not-saved"
	// OutlookFromURL means configured-by-url supplied the password; no credential store is touched.
	OutlookFromURL PasswordOutlook = "from-url"
	// OutlookStoreUnsupported means neither backend Apply would try is reachable here.
	OutlookStoreUnsupported PasswordOutlook = "store-unsupported"
)

// PreviewRow is one review line; it crosses the bridge verbatim as Scan's return.
type PreviewRow struct {
	UUID       string `json:"uuid"`
	Name       string `json:"name"`
	Importable bool   `json:"importable"`

	// Populated only when Importable.
	Kind            string          `json:"kind,omitempty"`
	Host            *string         `json:"host,omitempty"`
	Port            *int            `json:"port,omitempty"`
	Database        *string         `json:"database,omitempty"`
	Username        *string         `json:"username,omitempty"`
	PasswordOutlook PasswordOutlook `json:"passwordOutlook,omitempty"`

	// Populated only when !Importable: one of four "no row" reasons.
	SkipReason string `json:"skipReason,omitempty"`
	SkipDetail string `json:"skipDetail,omitempty"`

	// Warnings that do not block import (name-truncated, ssh-tunnel-dropped).
	Warnings []string `json:"warnings"`
}

// Preview is one Scan's answer from file reads only; the macOS Keychain would double the
// authorization panels.
type Preview struct {
	ProjectDir string       `json:"projectDir"`
	Rows       []PreviewRow `json:"rows"`
}

// Scan parses the data-source files, maps engines and fields, finds the IntelliJ config and reads
// security.xml, so KEEPASS gets OutlookStoreUnsupported.
func Scan(projectDir string) (*Preview, error) {
	project, err := ParseProject(projectDir)
	if err != nil {
		return nil, err
	}

	candidates := discoverCandidates(project.CreatedIn)
	var cfg SecurityConfig
	if len(candidates) > 0 {
		cfg = ReadSecurityXML(candidates[0].Dir)
	}

	// project.Dir, not projectDir: ParseProject normalized a .idea pick to the project root.
	preview := &Preview{ProjectDir: project.Dir, Rows: []PreviewRow{}}
	for _, ds := range project.DataSources {
		preview.Rows = append(preview.Rows, previewRowFor(ds, project.Dir, cfg))
	}
	return preview, nil
}

func discoverCandidates(createdIn string) []ConfigCandidate {
	root, err := jetBrainsConfigRoot()
	if err != nil {
		return nil
	}
	candidates, _ := DiscoverConfigDirs(root, createdIn)
	return candidates
}

func previewRowFor(ds DataSource, projectDir string, cfg SecurityConfig) PreviewRow {
	name, truncated := truncateName(ds.Name)
	row := PreviewRow{UUID: ds.UUID, Name: name, Warnings: []string{}}
	if truncated {
		row.Warnings = append(row.Warnings, WarnNameTruncated)
	}
	if ds.SSHEnabled {
		row.Warnings = append(row.Warnings, WarnSSHTunnelDropped)
	}

	fields, ok, skipCode, skipDetail := resolveFields(ds, projectDir)
	if !ok {
		row.SkipReason = skipCode
		row.SkipDetail = skipDetail
		return row
	}

	row.Importable = true
	row.Kind = fields.Kind
	row.Host = fields.Host
	row.Port = fields.Port
	row.Database = fields.Database
	row.Username = fields.Username
	row.PasswordOutlook = outlookFor(ds, fields, cfg)
	return row
}

// outlookFor classifies from file reads; KEEPASS is checked before LookupOrder, as in
// lookupPassword.
func outlookFor(ds DataSource, fields ResolvedFields, cfg SecurityConfig) PasswordOutlook {
	if fields.FromURL {
		return OutlookFromURL
	}
	if ds.HasLocal && (ds.SecretStorage == "memory" || ds.SecretStorage == "forget") {
		return OutlookNotSaved
	}
	if cfg.Provider == "MEMORY_ONLY" || cfg.Provider == "DO_NOT_STORE" {
		return OutlookNotSaved
	}
	if cfg.Provider == "KEEPASS" {
		return OutlookStoreUnsupported
	}

	order := LookupOrder(cfg.Provider)
	if len(order) == 0 {
		return OutlookNotSaved
	}
	for _, backend := range order {
		if backend == "keychain" && keychainSupported {
			return OutlookWillAttempt
		}
	}
	return OutlookStoreUnsupported
}
