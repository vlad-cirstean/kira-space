package repos

import (
	"database/sql"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appsettings"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

var layoutLeaves = sqlb.LeafTable{Table: kiraschema.UiLayout.Table, Key: kiraschema.UiLayout.Key, Value: kiraschema.UiLayout.Value}

// layoutSelectAllSQL is the "every stored leaf" query repos.New prepares once.
var layoutSelectAllSQL = func() string {
	q, _ := sqlb.SQLite.Select(layoutLeaves.Key, layoutLeaves.Value).From(layoutLeaves.Table).Build()
	return q
}()

// LayoutRepo reads and writes the `ui_layout` table — Studio's own LayoutRepo, trimmed to
// this app's own model.Layout.
type LayoutRepo struct {
	DB      *sql.DB
	Dialect sqlb.Dialect

	// selectAll is prepared once by repos.New; nil when constructed directly, falling back to an
	// ad-hoc query.
	selectAll *sql.Stmt
}

func modeWidthKey(mode string) string { return "modes." + mode + ".project.width" }
func modeWidthUserSetKey(mode string) string {
	return "modes." + mode + ".project.widthUserSet"
}
func modeHeightKey(mode string) string { return "modes." + mode + ".operations.height" }

func decodeLayout(stored map[string]json.RawMessage) model.Layout {
	result := model.DefaultLayout()
	appsettings.Leaf(stored, "panel.project.visible", &result.Panel.Project.Visible)
	for mode, sizes := range result.Modes {
		appsettings.Leaf(stored, modeWidthKey(mode), &sizes.Project.Width)
		appsettings.Leaf(stored, modeWidthUserSetKey(mode), &sizes.Project.WidthUserSet)
		appsettings.Leaf(stored, modeHeightKey(mode), &sizes.Operations.Height)
		result.Modes[mode] = sizes
	}
	appsettings.LeafValid(stored, "panel.ade.width", &result.Panel.Ade.Width, model.ValidAdePanelWidth)
	appsettings.Leaf(stored, "panel.ade.sideOpen", &result.Panel.Ade.SideOpen)
	appsettings.LeafValid(stored, "panel.ade.sideWidth", &result.Panel.Ade.SideWidth, model.ValidAdeSideWidth)
	appsettings.LeafValid(stored, "panel.cellEditor.height", &result.Panel.CellEditor.Height, model.ValidCellEditorHeight)
	return result
}

// applyModesPatch skips a mode outside the app's vocabulary; the bridge rejects those up front.
func applyModesPatch(merged *model.Layout, modes map[string]model.PanelSizesPatch) {
	for mode, patch := range modes {
		sizes, ok := merged.Modes[mode]
		if !ok {
			continue
		}
		if patch.Project != nil && patch.Project.Width != nil {
			sizes.Project.Width = *patch.Project.Width
		}
		if patch.Project != nil && patch.Project.WidthUserSet != nil {
			sizes.Project.WidthUserSet = *patch.Project.WidthUserSet
		}
		if patch.Operations != nil && patch.Operations.Height != nil {
			sizes.Operations.Height = *patch.Operations.Height
		}
		merged.Modes[mode] = sizes
	}
}

func applyAdePatch(merged *model.PanelAde, patch model.PanelAdePatch) {
	if patch.Width != nil {
		merged.Width = *patch.Width
	}
	if patch.SideOpen != nil {
		merged.SideOpen = *patch.SideOpen
	}
	if patch.SideWidth != nil {
		merged.SideWidth = *patch.SideWidth
	}
}

func (r *LayoutRepo) GetAll() (model.Layout, error) {
	stored, err := sqlb.QueryLeaves(r.DB, r.Dialect, r.selectAll, layoutLeaves)
	if err != nil {
		return model.Layout{}, err
	}
	return decodeLayout(stored), nil
}

// Set writes every leaf in one transaction; SetMaxOpenConns(1) makes its Begin hold the only
// connection, so no Set races it.
func (r *LayoutRepo) Set(patch model.LayoutPatch) (model.Layout, error) {
	var merged model.Layout
	err := sqlb.UpdateLeaves(r.DB, r.Dialect, r.selectAll, layoutLeaves, func(tx *sql.Tx, stored map[string]json.RawMessage) error {
		merged = decodeLayout(stored)
		applyModesPatch(&merged, patch.Modes)
		if p := patch.Panel; p != nil {
			if p.Project != nil && p.Project.Visible != nil {
				merged.Panel.Project.Visible = *p.Project.Visible
			}
			if p.Ade != nil {
				applyAdePatch(&merged.Panel.Ade, *p.Ade)
			}
			if p.CellEditor != nil && p.CellEditor.Height != nil {
				merged.Panel.CellEditor.Height = *p.CellEditor.Height
			}
		}

		leaves := make([]sqlb.Leaf, 0, 5+3*len(merged.Modes))
		leaves = append(leaves,
			sqlb.Leaf{Key: "panel.project.visible", Value: merged.Panel.Project.Visible},
			sqlb.Leaf{Key: "panel.ade.width", Value: merged.Panel.Ade.Width},
			sqlb.Leaf{Key: "panel.ade.sideOpen", Value: merged.Panel.Ade.SideOpen},
			sqlb.Leaf{Key: "panel.ade.sideWidth", Value: merged.Panel.Ade.SideWidth},
			sqlb.Leaf{Key: "panel.cellEditor.height", Value: merged.Panel.CellEditor.Height},
		)
		for mode, sizes := range merged.Modes {
			leaves = append(leaves,
				sqlb.Leaf{Key: modeWidthKey(mode), Value: sizes.Project.Width},
				sqlb.Leaf{Key: modeWidthUserSetKey(mode), Value: sizes.Project.WidthUserSet},
				sqlb.Leaf{Key: modeHeightKey(mode), Value: sizes.Operations.Height},
			)
		}
		return sqlb.UpsertLeafList(tx, r.Dialect, layoutLeaves, leaves)
	})
	if err != nil {
		return model.Layout{}, err
	}
	return merged, nil
}
