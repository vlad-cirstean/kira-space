package appflow_test

import (
	"errors"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// the ADE panel width is a layout leaf, patched alone, kept across a restart and range-checked.
func TestLayoutAdePanelWidth(t *testing.T) {
	app := wireapp.New(t)
	width := 480.0
	patch := model.LayoutPatch{Panel: &model.PanelsPatch{Ade: &model.PanelAdePatch{Width: &width}}}
	merged, err := app.W.Layout.Set(bridge.LayoutSetArgs{Patch: patch})
	if err != nil || merged.Panel.Ade.Width != 480 {
		t.Fatalf("Layout.Set = %+v, %v, want ade width 480", merged.Panel.Ade, err)
	}
	if got := merged.Modes["git"].Project.Width; got != 260 {
		t.Errorf("project width = %v, want the 260 default untouched", got)
	}

	app.Restart()
	got, err := app.W.Layout.GetAll()
	if err != nil || got.Panel.Ade.Width != 480 {
		t.Fatalf("Layout.GetAll after restart = %+v, %v, want ade width 480", got.Panel.Ade, err)
	}

	tooNarrow := 100.0
	bad := model.LayoutPatch{Panel: &model.PanelsPatch{Ade: &model.PanelAdePatch{Width: &tooNarrow}}}
	_, err = app.W.Layout.Set(bridge.LayoutSetArgs{Patch: bad})
	var coded *ipcerr.Error
	if !errors.As(err, &coded) || coded.Code != string(ipcerr.CodeContract) {
		t.Fatalf("Layout.Set(width 100) = %v, want %s", err, ipcerr.CodeContract)
	}
}

// the task details side is open by default; its state and width are kept across a restart, and a
// width outside the drag range is refused.
func TestLayoutAdeSide(t *testing.T) {
	app := wireapp.New(t)
	set := func(p model.PanelAdePatch) (model.Layout, error) {
		return app.W.Layout.Set(bridge.LayoutSetArgs{Patch: model.LayoutPatch{Panel: &model.PanelsPatch{Ade: &p}}})
	}
	if got, err := app.W.Layout.GetAll(); err != nil || got.Panel.Ade != (model.PanelAde{SideOpen: true}) {
		t.Fatalf("Layout.GetAll default = %+v, %v, want the side open at its default width", got.Panel.Ade, err)
	}
	closed, width := false, 420.0
	if _, err := set(model.PanelAdePatch{SideWidth: &width}); err != nil {
		t.Fatalf("Layout.Set(sideWidth) = %v", err)
	}
	merged, err := set(model.PanelAdePatch{SideOpen: &closed})
	want := model.PanelAde{SideWidth: 420}
	if err != nil || merged.Panel.Ade != want {
		t.Fatalf("Layout.Set(sideOpen) = %+v, %v, want %+v", merged.Panel.Ade, err, want)
	}

	app.Restart()
	got, err := app.W.Layout.GetAll()
	if err != nil || got.Panel.Ade != want {
		t.Fatalf("Layout.GetAll after restart = %+v, %v, want %+v", got.Panel.Ade, err, want)
	}

	for _, w := range []float64{100, 900} {
		_, err = set(model.PanelAdePatch{SideWidth: &w})
		var coded *ipcerr.Error
		if !errors.As(err, &coded) || coded.Code != string(ipcerr.CodeContract) {
			t.Fatalf("Layout.Set(sideWidth %v) = %v, want %s", w, err, ipcerr.CodeContract)
		}
	}
}

// the cell editor dock height is a layout leaf, kept across a restart and range-checked.
func TestLayoutCellEditorHeight(t *testing.T) {
	app := wireapp.New(t)
	set := func(h float64) (model.Layout, error) {
		return app.W.Layout.Set(bridge.LayoutSetArgs{Patch: model.LayoutPatch{Panel: &model.PanelsPatch{CellEditor: &model.PanelCellEditorPatch{Height: &h}}}})
	}
	if got, err := app.W.Layout.GetAll(); err != nil || got.Panel.CellEditor.Height != 180 {
		t.Fatalf("Layout.GetAll default = %+v, %v, want cell editor height 180", got.Panel.CellEditor, err)
	}
	if merged, err := set(300); err != nil || merged.Panel.CellEditor.Height != 300 {
		t.Fatalf("Layout.Set = %+v, %v, want cell editor height 300", merged.Panel.CellEditor, err)
	}

	app.Restart()
	got, err := app.W.Layout.GetAll()
	if err != nil || got.Panel.CellEditor.Height != 300 {
		t.Fatalf("Layout.GetAll after restart = %+v, %v, want cell editor height 300", got.Panel.CellEditor, err)
	}
	app.Contract(t, "layout-cell-editor", "LayoutService.GetAll#cellEditor", got)

	for _, h := range []float64{50, 900} {
		_, err = set(h)
		var coded *ipcerr.Error
		if !errors.As(err, &coded) || coded.Code != string(ipcerr.CodeContract) {
			t.Fatalf("Layout.Set(height %v) = %v, want %s", h, err, ipcerr.CodeContract)
		}
	}
}

// panel sizes are per module; a patch to one module leaves the others at their own values.
func TestLayoutPanelSizesPerModule(t *testing.T) {
	app := wireapp.New(t)
	width, height, userSet := 410.0, 310.0, true
	patch := model.LayoutPatch{Modes: map[string]model.PanelSizesPatch{
		"git": {Project: &model.ProjectSizePatch{Width: &width, WidthUserSet: &userSet}, Operations: &model.OperationsSizePatch{Height: &height}},
	}}
	merged, err := app.W.Layout.Set(bridge.LayoutSetArgs{Patch: patch})
	if err != nil || merged.Modes["git"].Project.Width != width || merged.Modes["git"].Operations.Height != height {
		t.Fatalf("Layout.Set = %+v, %v, want 410/310", merged.Modes["git"], err)
	}
	if got := merged.Modes["automations"]; got != wireapp.DefaultPanelSizes() {
		t.Errorf("automations sizes = %+v, want the defaults untouched", got)
	}

	app.Restart()
	got, err := app.W.Layout.GetAll()
	if err != nil || got.Modes["git"].Project.Width != width || !got.Modes["git"].Project.WidthUserSet || got.Modes["automations"] != wireapp.DefaultPanelSizes() {
		t.Fatalf("Layout.GetAll after restart = %+v, %v", got.Modes, err)
	}

	unknown := model.LayoutPatch{Modes: map[string]model.PanelSizesPatch{"bogus": {}}}
	_, err = app.W.Layout.Set(bridge.LayoutSetArgs{Patch: unknown})
	var coded *ipcerr.Error
	if !errors.As(err, &coded) || coded.Code != string(ipcerr.CodeContract) {
		t.Fatalf("Layout.Set(unknown mode) = %v, want %s", err, ipcerr.CodeContract)
	}
}
