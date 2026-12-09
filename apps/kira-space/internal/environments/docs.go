package environments

import (
	_ "embed"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

//go:embed environments_intro.md
var intro string

const envIntro = "An environment holds variables. A collection reads the active environment or one it pins; its variables yield to the environment's."

// DocModel is the AGENTS.md model of the environments folder.
func DocModel() (configfs.DocModel, error) {
	d, err := newDecoders()
	if err != nil {
		return configfs.DocModel{}, err
	}
	e := d.doc
	e.App, e.Pattern, e.Format, e.Intro = "Space", "<id>.environment.yaml", "YAML", envIntro
	return configfs.DocModel{App: "Space", Title: "Environments", Intro: intro, Sections: []configfs.DocModel{e}}, nil
}
