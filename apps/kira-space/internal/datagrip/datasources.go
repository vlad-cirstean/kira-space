package datagrip

import (
	"encoding/xml"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// maxProjectFileBytes bounds each project XML read, as postman.Parse does, so a pathological file
// fails loudly, not by OOM.
const maxProjectFileBytes = 8 << 20

// DataSource is one <data-source> correlated across dataSources.xml (always) and
// dataSources.local.xml (optional, usually gitignored).
type DataSource struct {
	UUID            string
	Name            string
	DriverRef       string
	JDBCURL         string
	ConfiguredByURL bool

	// From the local file by uuid; HasLocal false means absent, so zero values never read as "no
	// username".
	HasLocal      bool
	Username      string
	SecretStorage string // "master_key" | "memory" | "forget" | "" (absent/unrecognised)
	DBMS          string // <database-info dbms="…">, e.g. "POSTGRES"; "" if not yet connected once
	SSHEnabled    bool
}

// Project is one Scan's parsed input: every data source the shared file names, in document order,
// with the local file's overlay.
type Project struct {
	Dir         string
	DataSources []DataSource
	CreatedIn   string
}

// xmlSharedDoc and xmlLocalDoc match both real root shapes (<project> and <application>) by keying
// on the root's children, not its name.
type xmlSharedDoc struct {
	Components []xmlSharedComponent `xml:"component"`
}

type xmlSharedComponent struct {
	Name        string            `xml:"name,attr"`
	DataSources []xmlSharedSource `xml:"data-source"`
}

type xmlSharedSource struct {
	Name            string `xml:"name,attr"`
	UUID            string `xml:"uuid,attr"`
	DriverRef       string `xml:"driver-ref"`
	JDBCURL         string `xml:"jdbc-url"`
	ConfiguredByURL bool   `xml:"configured-by-url"`
}

type xmlLocalDoc struct {
	Components []xmlLocalComponent `xml:"component"`
}

type xmlLocalComponent struct {
	Name        string           `xml:"name,attr"`
	CreatedIn   string           `xml:"created-in,attr"`
	DataSources []xmlLocalSource `xml:"data-source"`
}

type xmlLocalSource struct {
	Name          string `xml:"name,attr"`
	UUID          string `xml:"uuid,attr"`
	UserName      string `xml:"user-name"`
	SecretStorage string `xml:"secret-storage"`
	DatabaseInfo  struct {
		DBMS string `xml:"dbms,attr"`
	} `xml:"database-info"`
	SSHProperties *struct {
		Enabled bool `xml:"enabled"`
	} `xml:"ssh-properties"`
}

// ParseProject correlates a project's two data-source files; dir may be the project folder or its
// .idea folder.
func ParseProject(dir string) (*Project, error) {
	ideaDir, err := resolveIdeaDir(dir)
	if err != nil {
		return nil, err
	}

	shared, err := readSharedDoc(ideaDir)
	if err != nil {
		return nil, err
	}

	localByUUID, createdIn, err := readLocalDoc(ideaDir)
	if err != nil {
		return nil, err
	}

	// Dir is ideaDir's parent, so expandMacros resolves $PROJECT_DIR$ to the project root, not
	// .idea.
	project := &Project{Dir: filepath.Dir(ideaDir), CreatedIn: createdIn}
	project.DataSources = dataSourcesFrom(shared, localByUUID)
	return project, nil
}

func readSharedDoc(ideaDir string) (xmlSharedDoc, error) {
	sharedData, err := readBoundedXML(filepath.Join(ideaDir, "dataSources.xml"))
	if err != nil {
		return xmlSharedDoc{}, err
	}
	if sharedData == nil {
		return xmlSharedDoc{}, fmt.Errorf("datagrip: %s has no dataSources.xml", ideaDir)
	}
	var shared xmlSharedDoc
	if err := xml.Unmarshal(sharedData, &shared); err != nil {
		return xmlSharedDoc{}, fmt.Errorf("datagrip: dataSources.xml is not valid XML: %w", err)
	}
	return shared, nil
}

// readLocalDoc reads the optional local file, returning the per-uuid map and createdIn; both zero
// when absent.
func readLocalDoc(ideaDir string) (map[string]xmlLocalSource, string, error) {
	localData, err := readBoundedXML(filepath.Join(ideaDir, "dataSources.local.xml"))
	if err != nil {
		return nil, "", err
	}
	localByUUID := map[string]xmlLocalSource{}
	if localData == nil {
		return localByUUID, "", nil
	}
	var local xmlLocalDoc
	if err := xml.Unmarshal(localData, &local); err != nil {
		return nil, "", fmt.Errorf("datagrip: dataSources.local.xml is not valid XML: %w", err)
	}
	createdIn := ""
	for _, c := range local.Components {
		if c.Name != "dataSourceStorageLocal" {
			continue
		}
		if c.CreatedIn != "" {
			createdIn = c.CreatedIn
		}
		for _, ds := range c.DataSources {
			if ds.UUID != "" {
				localByUUID[ds.UUID] = ds
			}
		}
	}
	return localByUUID, createdIn, nil
}

// dataSourcesFrom correlates shared entries, in document order, against localByUUID.
func dataSourcesFrom(shared xmlSharedDoc, localByUUID map[string]xmlLocalSource) []DataSource {
	var out []DataSource
	for _, c := range shared.Components {
		if c.Name != "DataSourceManagerImpl" && c.Name != "dataSourceStorage" {
			continue
		}
		for _, ds := range c.DataSources {
			one := DataSource{
				UUID: ds.UUID, Name: ds.Name, DriverRef: ds.DriverRef,
				JDBCURL: ds.JDBCURL, ConfiguredByURL: ds.ConfiguredByURL,
			}
			if l, ok := localByUUID[ds.UUID]; ok {
				one.HasLocal = true
				one.Username = l.UserName
				one.SecretStorage = l.SecretStorage
				one.DBMS = l.DatabaseInfo.DBMS
				one.SSHEnabled = l.SSHProperties != nil && l.SSHProperties.Enabled
			}
			out = append(out, one)
		}
	}
	return out
}

func resolveIdeaDir(dir string) (string, error) {
	abs, err := filepath.Abs(dir)
	if err != nil {
		return "", fmt.Errorf("datagrip: %s: %w", dir, err)
	}
	dir = abs
	info, err := fileservice.Host().Stat(dir)
	if err != nil {
		return "", fmt.Errorf("datagrip: %s: %w", dir, err)
	}
	if !info.Dir {
		return "", fmt.Errorf("datagrip: %s is not a directory", dir)
	}
	if filepath.Base(dir) == ".idea" {
		if _, err := fileservice.Host().Stat(filepath.Join(dir, "dataSources.xml")); err == nil {
			return dir, nil
		}
	}
	ideaDir := filepath.Join(dir, ".idea")
	if _, err := fileservice.Host().Stat(filepath.Join(ideaDir, "dataSources.xml")); err != nil {
		return "", fmt.Errorf("datagrip: no .idea/dataSources.xml found under %s", dir)
	}
	return ideaDir, nil
}

// readBoundedXML returns (nil, nil) for a missing path (the local file is routinely absent); any
// other read failure is an error.
func readBoundedXML(path string) ([]byte, error) {
	f, _, err := fileservice.Host().Open(path)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, nil
		}
		return nil, fmt.Errorf("datagrip: %w", err)
	}
	defer f.Close()

	limited := io.LimitReader(f, maxProjectFileBytes+1)
	data, err := io.ReadAll(limited)
	if err != nil {
		return nil, fmt.Errorf("datagrip: read %s: %w", path, err)
	}
	if len(data) > maxProjectFileBytes {
		return nil, fmt.Errorf("datagrip: %s is larger than %d bytes", path, maxProjectFileBytes)
	}
	return data, nil
}

// productPrefixFromCreatedIn extracts the build-code prefix ("DB" from "DB-243.22562.220") to rank
// config directories.
func productPrefixFromCreatedIn(createdIn string) string {
	code, _, _ := strings.Cut(createdIn, "-")
	return code
}
