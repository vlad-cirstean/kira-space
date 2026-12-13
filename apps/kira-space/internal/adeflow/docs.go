package adeflow

import (
	"github.com/kirathecat/kira-studio/internal/configfs"
)

const folderIntro = "This folder holds playbooks (`<id>.md`)."

// DocModel is the workflows folder AGENTS.md source: the playbooks section.
func DocModel() configfs.DocModel {
	return configfs.DocModel{
		App:      "Space",
		Title:    "Workflows",
		Intro:    folderIntro,
		Sections: []configfs.DocModel{PlaybookDocModel()},
	}
}
