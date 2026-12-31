package flowharness

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/grpcclient"
)

// The parts that need no app type live in rig, shared with wireapp.
type (
	Repo            = rig.Repo
	Bare            = rig.Bare
	HistorySpec     = rig.HistorySpec
	Docker          = rig.Docker
	Browser         = rig.Browser
	FileOpener      = rig.FileOpener
	ClipImage       = rig.ClipImage
	ImageClipboard  = rig.ImageClipboard
	KeepAwakeDriver = rig.KeepAwakeDriver
	Clipboard       = rig.Clipboard
	Shortcuts       = rig.Shortcuts
	WindowFocus     = rig.WindowFocus
	Request         = rig.Request
	Call            = rig.Call
	HTTPServer      = rig.HTTPServer
	HTTPSServer     = rig.HTTPSServer
	GRPCServer      = rig.GRPCServer
	GRPCOpt         = rig.GRPCOpt
)

const (
	EnvDocker = rig.EnvDocker
	LabelKey  = rig.LabelKey
	Image     = rig.Image
	NFDName   = rig.NFDName
)

var (
	NewRepo              = rig.NewRepo
	BareRemote           = rig.BareRemote
	History              = rig.History
	SmartHTTP            = rig.SmartHTTP
	RequireDocker        = rig.RequireDocker
	CAFile               = rig.CAFile
	HTTP                 = rig.HTTP
	HTTPS                = rig.HTTPS
	GRPC                 = rig.GRPC
	WithGRPCTLS          = rig.WithGRPCTLS
	WithRequiredMetadata = rig.WithRequiredMetadata
	WithExtraMethod      = rig.WithExtraMethod
	WithGRPCAddr         = rig.WithGRPCAddr
	Silent               = rig.Silent
)

// SilentAccepting is rig's, with this process's descriptor cache for the address dropped: the cache
// keys on the target, so a reused port would serve a closed server's schema.
func SilentAccepting(t testing.TB) (string, <-chan struct{}) {
	t.Helper()
	addr, accepted := rig.SilentAccepting(t)
	grpcclient.InvalidateCache(grpcclient.Source{Mode: grpcclient.SourceReflection, Target: addr})
	return addr, accepted
}
