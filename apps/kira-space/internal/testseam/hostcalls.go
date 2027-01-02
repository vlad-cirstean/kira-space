package testseam

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/localauth"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Host calls of the seams the options document turns on. An error crosses as ipcerr.
const (
	EditorOpen             = "test.editor.open"
	ImageClipboardMulti    = "test.imageClipboard.multi"
	ImageClipboardWrite    = "test.imageClipboard.write"
	KeepAwakeAcquire       = "test.keepAwake.acquire"
	KeepAwakeRelease       = "test.keepAwake.release"
	OSAuthAvailable        = "test.osAuth.available"
	OSAuthEvaluate         = "test.osAuth.evaluate"
	McpInstallerInstall    = "test.mcpInstaller.install"
	McpInstallerRegistered = "test.mcpInstaller.registered"
	FileHandlersResolve    = "test.fileHandlers.resolve"
	FileHandlersDefault    = "test.fileHandlers.default"
	FileHandlersSetDefault = "test.fileHandlers.setDefault"
	FileHandlersSelf       = "test.fileHandlers.self"
	WindowFocusFocused     = "test.windowFocus.focused"
	WindowFocusFocus       = "test.windowFocus.focus"
	AzLocate               = "test.az.locate"
	AzRun                  = "test.az.run"
	DockerBootProbe        = "test.docker.bootProbe"
)

type EditorOpenArgs struct {
	Paths []string `json:"paths"`
}

type EditorOpenResult struct {
	// Missing stands for editorlaunch.ErrNotFound.
	Missing bool `json:"missing"`
}

type ImageClipboardMultiResult struct {
	Multi bool `json:"multi"`
}

type ImageClipboardWriteArgs struct {
	// Paths exist until the call returns.
	Paths []string `json:"paths"`
}

type OSAuthAvailableResult struct {
	Available bool `json:"available"`
}

type OSAuthEvaluateArgs struct {
	Reason string `json:"reason"`
}

type OSAuthEvaluateResult struct {
	Outcome localauth.Outcome `json:"outcome"`
}

type McpInstallArgs struct {
	Name       string `json:"name"`
	URL        string `json:"url"`
	HelperPath string `json:"helperPath"`
}

type McpInstallResult struct {
	Outcome string   `json:"outcome"`
	Detail  string   `json:"detail"`
	Probed  []string `json:"probed"`
}

type McpRegisteredArgs struct {
	Name string `json:"name"`
}

type McpRegisteredResult struct {
	Registered bool `json:"registered"`
}

type FileHandlersResolveArgs struct {
	Ext string `json:"ext"`
}

type FileHandlersResolveResult struct {
	UTI     string `json:"uti"`
	Dynamic bool   `json:"dynamic"`
}

type FileHandlersDefaultArgs struct {
	UTI string `json:"uti"`
}

type FileHandlersSetDefaultArgs struct {
	UTI     string `json:"uti"`
	AppPath string `json:"appPath"`
}

type FileHandlersAppResult struct {
	App filehandlers.App `json:"app"`
}

type WindowFocusArgs struct {
	Key string `json:"key"`
}

type WindowFocusedResult struct {
	Focused bool `json:"focused"`
}

type WindowFocusResult struct {
	Found bool `json:"found"`
}

type AzLocateArgs struct {
	Name string `json:"name"`
}

type AzLocateResult struct {
	Path   string   `json:"path"`
	Probed []string `json:"probed"`
	Found  bool     `json:"found"`
}

type AzRunArgs struct {
	Path string   `json:"path"`
	Args []string `json:"args"`
}

type AzRunResult struct {
	Stdout []byte `json:"stdout"`
	// Failed stands for a *toolexec.ExecError with ExitCode and Stderr.
	Failed   bool   `json:"failed"`
	ExitCode int    `json:"exitCode"`
	Stderr   string `json:"stderr"`
}

// DockerBoot is the engine's boot marker: in the call the real one, in the result what the app
// sees.
type DockerBoot struct {
	ID   string `json:"id"`
	AtMs int64  `json:"atMs"`
}

var HostCalls = append([]hostcall.Method{
	{Name: EditorOpen, Args: EditorOpenArgs{}, Result: EditorOpenResult{}},
	{Name: ImageClipboardMulti, Args: hostcall.Empty{}, Result: ImageClipboardMultiResult{}},
	{Name: ImageClipboardWrite, Args: ImageClipboardWriteArgs{}, Result: hostcall.Empty{}},
	{Name: KeepAwakeAcquire, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: KeepAwakeRelease, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: OSAuthAvailable, Args: hostcall.Empty{}, Result: OSAuthAvailableResult{}},
	{Name: OSAuthEvaluate, Args: OSAuthEvaluateArgs{}, Result: OSAuthEvaluateResult{}},
	{Name: McpInstallerInstall, Args: McpInstallArgs{}, Result: McpInstallResult{}},
	{Name: McpInstallerRegistered, Args: McpRegisteredArgs{}, Result: McpRegisteredResult{}},
	{Name: FileHandlersResolve, Args: FileHandlersResolveArgs{}, Result: FileHandlersResolveResult{}},
	{Name: FileHandlersDefault, Args: FileHandlersDefaultArgs{}, Result: FileHandlersAppResult{}},
	{Name: FileHandlersSetDefault, Args: FileHandlersSetDefaultArgs{}, Result: hostcall.Empty{}},
	{Name: FileHandlersSelf, Args: hostcall.Empty{}, Result: FileHandlersAppResult{}},
	{Name: WindowFocusFocused, Args: WindowFocusArgs{}, Result: WindowFocusedResult{}},
	{Name: WindowFocusFocus, Args: WindowFocusArgs{}, Result: WindowFocusResult{}},
	{Name: AzLocate, Args: AzLocateArgs{}, Result: AzLocateResult{}},
	{Name: AzRun, Args: AzRunArgs{}, Result: AzRunResult{}},
	{Name: DockerBootProbe, Args: DockerBoot{}, Result: DockerBoot{}},
}, codeHostCalls...)
