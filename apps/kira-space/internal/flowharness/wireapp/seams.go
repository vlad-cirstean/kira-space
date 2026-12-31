package wireapp

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// AzCLI answers the Azure Repos provider's two az seams, as fakeaz.Az does.
type AzCLI interface {
	Locate(name string) (path string, probed []string, found bool)
	Run(ctx context.Context, path string, args []string) ([]byte, error)
}

// seamCall answers the host calls of the seams the options document turns on; known is false for
// any other method.
func (a *App) seamCall(ctx context.Context, method string, args json.RawMessage) (out any, known bool, err error) {
	done := hostcall.Empty{}
	switch method {
	case testseam.EditorOpen:
		out, err = with(args, func(r testseam.EditorOpenArgs) (any, error) {
			return testseam.EditorOpenResult{Missing: a.Editor.open(r.Paths)}, nil
		})
	case testseam.ImageClipboardMulti:
		out = testseam.ImageClipboardMultiResult{Multi: a.ImageClipboard.MultiImage()}
	case testseam.ImageClipboardWrite:
		out, err = with(args, func(r testseam.ImageClipboardWriteArgs) (any, error) {
			return done, a.ImageClipboard.WriteImages(r.Paths)
		})
	case testseam.KeepAwakeAcquire:
		out, err = done, a.KeepAwake.Acquire()
	case testseam.KeepAwakeRelease:
		a.KeepAwake.Release()
		out = done
	case testseam.OSAuthAvailable:
		out = testseam.OSAuthAvailableResult{Available: a.OSAuth.isAvailable()}
	case testseam.OSAuthEvaluate:
		out, err = with(args, func(r testseam.OSAuthEvaluateArgs) (any, error) {
			return testseam.OSAuthEvaluateResult{Outcome: a.OSAuth.evaluate(r.Reason)}, nil
		})
	case testseam.McpInstallerInstall:
		out, err = with(args, func(r testseam.McpInstallArgs) (any, error) {
			a.McpInstaller.install(McpInstall(r))
			return testseam.McpInstallResult{Outcome: harness.OutcomeInstalled}, nil
		})
	case testseam.McpInstallerRegistered:
		out, err = with(args, func(r testseam.McpRegisteredArgs) (any, error) {
			return testseam.McpRegisteredResult{Registered: a.McpInstaller.registered(r.Name)}, nil
		})
	case testseam.WindowFocusFocused:
		out, err = with(args, func(r testseam.WindowFocusArgs) (any, error) {
			return testseam.WindowFocusedResult{Focused: a.Focus.Focused(r.Key)}, nil
		})
	case testseam.WindowFocusFocus:
		out, err = with(args, func(r testseam.WindowFocusArgs) (any, error) {
			a.WindowMgr.raise(r.Key)
			return testseam.WindowFocusResult{Found: true}, nil
		})
	case testseam.DockerBootProbe:
		out, err = with(args, func(r testseam.DockerBoot) (any, error) {
			if a.boots == nil {
				return r, nil
			}
			return a.boots.Boot(r), nil
		})
	default:
		if out, known, err = a.fileHandlerCall(method, args); known {
			return out, true, err
		}
		if out, known, err = a.azCall(ctx, method, args); known {
			return out, true, err
		}
		return a.codeHostCall(ctx, method, args)
	}
	return out, true, err
}

func (a *App) fileHandlerCall(method string, args json.RawMessage) (out any, known bool, err error) {
	h := a.handlersDB
	if h == nil {
		return nil, false, nil
	}
	switch method {
	case testseam.FileHandlersResolve:
		out, err = with(args, func(r testseam.FileHandlersResolveArgs) (any, error) {
			uti, dynamic := h.Resolve(r.Ext)
			return testseam.FileHandlersResolveResult{UTI: uti, Dynamic: dynamic}, nil
		})
	case testseam.FileHandlersDefault:
		out, err = with(args, func(r testseam.FileHandlersDefaultArgs) (any, error) {
			app, err := h.Default(r.UTI)
			return testseam.FileHandlersAppResult{App: app}, err
		})
	case testseam.FileHandlersSetDefault:
		out, err = with(args, func(r testseam.FileHandlersSetDefaultArgs) (any, error) {
			return hostcall.Empty{}, h.SetDefault(r.UTI, r.AppPath)
		})
	case testseam.FileHandlersSelf:
		out = testseam.FileHandlersAppResult{App: h.Self()}
	default:
		return nil, false, nil
	}
	return out, true, err
}

func (a *App) azCall(ctx context.Context, method string, args json.RawMessage) (out any, known bool, err error) {
	az := a.az
	if az == nil {
		return nil, false, nil
	}
	switch method {
	case testseam.AzLocate:
		out, err = with(args, func(r testseam.AzLocateArgs) (any, error) {
			path, probed, found := az.Locate(r.Name)
			return testseam.AzLocateResult{Path: path, Probed: probed, Found: found}, nil
		})
	case testseam.AzRun:
		out, err = with(args, func(r testseam.AzRunArgs) (any, error) {
			stdout, err := az.Run(ctx, r.Path, r.Args)
			var failed *toolexec.ExecError
			if errors.As(err, &failed) {
				return testseam.AzRunResult{Failed: true, ExitCode: failed.ExitCode, Stderr: failed.Stderr}, nil
			}
			return testseam.AzRunResult{Stdout: stdout}, err
		})
	default:
		return nil, false, nil
	}
	return out, true, err
}
