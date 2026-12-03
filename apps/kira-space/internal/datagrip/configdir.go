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

// productPrefixByBuildCode maps a created-in build-code prefix to the product's config-directory
// folder prefix.
var productPrefixByBuildCode = map[string]string{
	"DB": "DataGrip", "IU": "IntelliJIdea", "IC": "IntelliJIdea", "PY": "PyCharm", "PC": "PyCharm",
	"WS": "WebStorm", "PS": "PhpStorm", "GO": "GoLand", "RM": "RubyMine", "CL": "CLion",
	"RD": "Rider", "DS": "DataSpell",
}

type ConfigCandidate struct {
	Dir     string
	Product string // the directory's own base name, e.g. "DataGrip2026.1"
}

// jetBrainsConfigRoot is the config-directory table minus the <version> product folder; Windows out
// of scope.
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

// DiscoverConfigDirs ranks JetBrains config dirs under root by createdIn; a candidate holds c.kdbx
// or options/security.xml.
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
		// Within a group, descending by folder name, which is descending by version.
		return candidates[i].Product > candidates[j].Product
	})
	return candidates, nil
}

// candidateRank orders: the created-in product, DataGrip itself (likeliest source), then the rest.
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

// SecurityConfig is security.xml's PasswordSafe component; Provider is "" for a missing or
// unparseable file.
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

// ReadSecurityXML reads options/security.xml; a missing or unparseable file returns the zero value.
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

// LookupOrder lists the backends to try, only the keychain; callers check cfg.Provider for KEEPASS
// to refuse distinctly.
func LookupOrder(provider string) []string {
	switch provider {
	case "KEEPASS", "MEMORY_ONLY", "DO_NOT_STORE":
		return nil
	default: // "KEYCHAIN", "", or anything unrecognised.
		return []string{"keychain"}
	}
}
