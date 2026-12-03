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

// productPrefixByBuildCode maps F2's created-in build-code prefix (before the first '-') to the
// product's own config-directory folder-name prefix (.2a).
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

// jetBrainsConfigRoot is F6's config-directory table, minus the `<version>` product folder itself
// — Windows has no case here (out of scope).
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

// DiscoverConfigDirs ranks JetBrains product config dirs under root, given createdIn (the build-code hint,
// "" if unknown). A dir is a candidate only with c.kdbx or options/security.xml, so unrelated folders are
// never tried.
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
		// .2: "within a group, descending by folder name" — descending by name is descending by
		// version for JetBrains' own <Product><YYYY>.<N> naming scheme.
		return candidates[i].Product > candidates[j].Product
	})
	return candidates, nil
}

// candidateRank is.2's three-group order: (a) the product named by created-in, (b) DataGrip itself
// (the row's own likeliest source even with no hint), (c) everything else.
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

// ReadSecurityXML reads <configDir>/options/security.xml (F5/F6's own storage convention — never
// treated as load-bearing: a missing or unparseable file returns the zero value, not an error).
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

// The keychain is the only backend tried. KEEPASS projects are handled by callers (apply.go lookupPassword,
// scan.go outlookFor) checking cfg.Provider directly, so they report a distinct refusal rather than
// "DataGrip never saved a password" (MEMORY_ONLY/DO_NOT_STORE). provider "" is treated as "KEYCHAIN".
func LookupOrder(provider string) []string {
	switch provider {
	case "KEEPASS", "MEMORY_ONLY", "DO_NOT_STORE":
		return nil
	default: // "KEYCHAIN", "", or anything unrecognised.
		return []string{"keychain"}
	}
}
