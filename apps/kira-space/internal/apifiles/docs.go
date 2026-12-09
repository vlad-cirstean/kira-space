package apifiles

import (
	_ "embed"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

//go:embed agents_intro.md
var agentsIntro string

const collectionIntro = "A collection holds variables and a tree of folders and requests. Requests are HTTP or gRPC."

// DocModel is the AGENTS.md model of the api folder: one section per file kind.
func DocModel() (configfs.DocModel, error) {
	d, err := newDecoders()
	if err != nil {
		return configfs.DocModel{}, err
	}
	c := d.collectionDoc
	c.App, c.Pattern, c.Format, c.Intro = "Space", "<id>.collection.yaml", "YAML", collectionIntro
	return configfs.DocModel{App: "Space", Title: "Api", Intro: agentsIntro, Sections: []configfs.DocModel{c}}, nil
}
