package appwire

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
)

// blockOut is the core as the block calls it. Every adapter reads w lazily: the block is built
// before most of it.
func (w *Wired) blockOut(opts Options) blockcore.Out {
	w.blockOps.w = w
	return blockcore.Out{
		Events: w.Emitter, Settings: settingsDoor{w}, Ops: &w.blockOps, Scripts: scriptsDoor{w}, Git: gitDoor{w},
		Installer: installerDoor{installer: w.installer(opts)}, Auth: authDoor{w}, Docker: dockerDoor{w},
		Tasks: tasksDoor{w}, UserEnv: userEnvDoor{opts.UserEnv}, Approvals: &approvalsDoor{w: w}, Prompts: promptsDoor{w},
		DbOps: w.dbSource, Connections: connectionsDoor{}, Processes: &processesDoor{},
	}
}
