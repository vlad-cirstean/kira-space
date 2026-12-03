package datagrip

import (
	"encoding/xml"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// productPrefixByBuildCode maps created-in build-code prefix (before the first '-') to the
// product's own config-directory folder-name prefix.
var productPrefixByBuildCode = map[string]string{
	"DB": "DataGrip", "IU": "IntelliJIdea", "IC": "IntelliJIdea", "PY": "PyCharm", "PC": "PyCharm",
	"WS": "WebStorm", "PS": "PhpStorm", "GO": "GoLand", "RM": "RubyMine", "CL": "CLion",
	"RD": "Rider", "DS": "DataSpell",
}

// ConfigCandidate is one ranked IDE config directory to try a credential lookup against.
type ConfigCandidate struct {
	Dir     string
	Product string // the directory's own base name, e.g. "DataGrip2026.1"
}

// jetBrainsConfigRoot is the config-directory table minus the `<version>` product folder; Windows is out of scope.
func jetBrainsConfigRoot() (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	if runtime.GOOS == "darwin" {
		return filepath.Join(home, "Library", "Application Support", "JetBrains"), nil
	}
	return filepath.Join(home, ".config", "JetBrains"), nil
}

// DiscoverConfigDirs ranks JetBrains product config dirs under root, given createdIn (build-code hint, "" if unknown); only a
// dir with c.kdbx or options/security.xml is a candidate.
func DiscoverConfigDirs(root, createdIn string) ([]ConfigCandidate, error) {
	entries, err := fileservice.Host().ReadDir(root)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, nil
		}
		return nil, err
	}

	var candidates []ConfigCandidate
	for _, e := range entries {
		if !e.Dir {
			continue
		}
		dir := filepath.Join(root, e.Name)
		if !looksLikeIDEConfigDir(dir) {
			continue
		}
		candidates = append(candidates, ConfigCandidate{Dir: dir, Product: e.Name})
	}

	wantedProduct := productPrefixByBuildCode[productPrefixFromCreatedIn(createdIn)]
	sort.SliceStable(candidates, func(i, j int) bool {
		ri, rj := candidateRank(candidates[i].Product, wantedProduct), candidateRank(candidates[j].Product, wantedProduct)
		if ri != rj {
			return ri < rj
		}
		// Within a group, descending by folder name, which is descending by version for JetBrains' <Product><YYYY>.<N> scheme.
		return candidates[i].Product > candidates[j].Product
	})
	return candidates, nil
}

// candidateRank orders three groups: (a) the product named by created-in, (b) DataGrip itself (the likeliest source even with
// no hint), (c) the rest.
func candidateRank(product, wantedProduct string) int {
	switch {
	case wantedProduct != "" && strings.HasPrefix(product, wantedProduct):
		return 0
	case strings.HasPrefix(product, "DataGrip"):
		return 1
	default:
		return 2
	}
}

func looksLikeIDEConfigDir(dir string) bool {
	if _, err := fileservice.Host().Stat(filepath.Join(dir, "c.kdbx")); err == nil {
		return true
	}
	if _, err := fileservice.Host().Stat(filepath.Join(dir, "options", "security.xml")); err == nil {
		return true
	}
	return false
}

// SecurityConfig is security.xml's PasswordSafe component. Provider is "" for a missing or unparseable
// file, treated as "try the keychain". Only Provider is read, to tell a KEEPASS project apart.
type SecurityConfig struct {
	Provider string
}

type xmlSecurityDoc struct {
	Components []struct {
		Name    string `xml:"name,attr"`
		Options []struct {
			Name  string `xml:"name,attr"`
			Value string `xml:"value,attr"`
		} `xml:"option"`
	} `xml:"component"`
}

// ReadSecurityXML reads <configDir>/options/security.xml; a missing or unparseable file returns the zero value, not an error.
func ReadSecurityXML(configDir string) SecurityConfig {
	data, err := fileservice.Host().ReadFile(filepath.Join(configDir, "options", "security.xml"))
	if err != nil {
		return SecurityConfig{}
	}
	var doc xmlSecurityDoc
	if err := xml.Unmarshal(data, &doc); err != nil {
		return SecurityConfig{}
	}
	var cfg SecurityConfig
	for _, c := range doc.Components {
		if c.Name != "PasswordSafe" {
			continue
		}
		for _, o := range c.Options {
			if o.Name == "PROVIDER" {
				cfg.Provider = o.Value
			}
		}
	}
	return cfg
}

// LookupOrder lists the backends to try: only the keychain. Callers check cfg.Provider directly for KEEPASS (apply.go, scan.go)
// so it gets a distinct refusal; provider "" counts as "KEYCHAIN".
func LookupOrder(provider string) []string {
	switch provider {
	case "KEEPASS", "MEMORY_ONLY", "DO_NOT_STORE":
		return nil
	default: // "KEYCHAIN", "", or anything unrecognised.
		return []string{"keychain"}
	}
}
