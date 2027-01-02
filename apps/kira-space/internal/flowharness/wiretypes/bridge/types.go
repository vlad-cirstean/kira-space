package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filesearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
)

type AdeTaskFileArgs struct {
	BranchID string                  `json:"branchId"`
	Path     string                  `json:"path"`
	IfStat   *codeworkspace.FileStat `json:"ifStat,omitempty"`
}

type AdeTaskFileWriteArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type AdeTaskFileBlameArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Line     int    `json:"line"`
}

type AdeTaskFilesSearchArgs struct {
	BranchID      string `json:"branchId"`
	WindowKey     string `json:"windowKey"`
	Query         string `json:"query"`
	Regex         bool   `json:"regex"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
}

type AdeTaskLaunchers struct {
	Reveal string `json:"reveal"`
	Editor bool   `json:"editor"`
}

type AdeTaskFilesDirArgs struct {
	BranchID string `json:"branchId"`
	Dir      string `json:"dir"`
}

type AdeTaskFilesFindArgs struct {
	BranchID string `json:"branchId"`
	Query    string `json:"query"`
}

type AdeTaskFileDir struct {
	Entries   []codeworkspace.FileEntry `json:"entries"`
	Truncated bool                      `json:"truncated"`
	Root      string                    `json:"root"`
	Main      bool                      `json:"main"`
}

type AdeTaskFileStatus struct {
	Status map[string]string `json:"status"`
}

type ReportFocusArgs struct {
	WindowKey         string `json:"windowKey"`
	Focused           bool   `json:"focused"`
	Module            string `json:"module"`
	ActiveTerminalID  string `json:"activeTerminalId"`
	AdeTaskID         string `json:"adeTaskId"`
	ActiveScriptRunID string `json:"activeScriptRunId"`
}

type AgentSessionWire struct {
	TerminalID string `json:"terminalId"`
	Cwd        string `json:"cwd"`
}

type AgentSessionsEvent struct {
	Sessions []AgentSessionWire `json:"sessions"`
}

type AppInfo struct {
	AppVersion string `json:"appVersion"`
	Go         string `json:"go"`
	KiraHome   string `json:"kiraHome"`
	RepoURL    string `json:"repoUrl"`
}

type CaptureItem struct {
	ID        string `json:"id"`
	Kind      string `json:"kind"`
	Text      string `json:"text"`
	Truncated bool   `json:"truncated"`
	Label     string `json:"label"`
	Title     string `json:"title"`
}

type CaptureWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type CaptureConfirmArgs struct {
	WindowKey string  `json:"windowKey"`
	ItemID    string  `json:"itemId"`
	Title     string  `json:"title"`
	Day       *string `json:"day"`
}

type CaptureResult struct {
	TaskID string `json:"taskId"`
	Notice string `json:"notice"`
}

type ToolsArgs struct {
	Refresh bool `json:"refresh"`
}

type Tool struct {
	Kind     string         `json:"kind"`
	Provider string         `json:"provider"`
	Label    string         `json:"label"`
	CLI      string         `json:"cli"`
	Setup    clisetup.Setup `json:"setup"`
	Status   ToolStatus     `json:"status"`
}

type ToolStatus struct {
	Kind    string   `json:"kind"`
	Path    string   `json:"path"`
	Version string   `json:"version"`
	Account string   `json:"account"`
	Site    string   `json:"site"`
	Reason  string   `json:"reason"`
	Probed  []string `json:"probed"`
}

type ToolsResult struct {
	Tools []Tool `json:"tools"`
}

type CodeWorkspaceIDArgs struct {
	ID string `json:"id"`
}

type CodeWorkspaceImportArgs struct {
	Path string `json:"path"`
}

type CodeWorkspaceRenameArgs struct {
	ID   string `json:"id"`
	Name string `json:"name"`
}

type CodeWorkspaceSetColorArgs struct {
	ID    string `json:"id"`
	Color string `json:"color"`
}

type CodeWorkspaceSetHiddenArgs struct {
	ID     string `json:"id"`
	Hidden bool   `json:"hidden"`
}

type CodeWorkspaceReorderArgs struct {
	IDs []string `json:"ids"`
}

type CodeWorkspaceReadFileArgs struct {
	ID        string                  `json:"id"`
	Path      string                  `json:"path"`
	IfStat    *codeworkspace.FileStat `json:"ifStat,omitempty"`
	IfHeadOid string                  `json:"ifHeadOid,omitempty"`
}

type CodeRepoHeadsArgs struct {
	IDs []string `json:"ids,omitempty"`
}

type CodeRepoHead struct {
	ID    string               `json:"id"`
	Head  *gitclient.HeadState `json:"head"`
	Error string               `json:"error,omitempty"`
}

type CodeRepoWorktreeLink struct {
	ID       string `json:"id"`
	ParentID string `json:"parentId"`
	Error    string `json:"error,omitempty"`
}

type CodeWorkspaceWriteFileArgs struct {
	ID       string `json:"id"`
	Path     string `json:"path"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type CodeWorkspaceWriteResult struct {
	Hash string `json:"hash"`
}

type CodeSearchEventErr struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

type CodeSearchEvent struct {
	SearchID string                   `json:"searchId"`
	Seq      int                      `json:"seq"`
	Files    []filesearch.FileMatches `json:"files"`
	Done     bool                     `json:"done"`
	Stats    *filesearch.Stats        `json:"stats,omitempty"`
	Error    *CodeSearchEventErr      `json:"error,omitempty"`
}

type CodeWorkspaceSearchHandle struct {
	SearchID string `json:"searchId"`
}

type ConfigSyncSetRepoArgs struct {
	URL       string `json:"url"`
	Branch    string `json:"branch"`
	WindowKey string `json:"windowKey"`
}

type ConfigSyncMinutesArgs struct {
	Minutes int `json:"minutes"`
}

type ConfigSyncModeArgs struct {
	Module string `json:"module"`
	Mode   string `json:"mode"`
}

type ConfigSyncDeactivateArgs struct {
	Module string `json:"module"`
	Unit   string `json:"unit"`
	Off    bool   `json:"off"`
}

type ConfigSyncFetchArgs struct {
	WindowKey string `json:"windowKey"`
}

type ConfigSyncApplyArgs struct {
	Token   string            `json:"token"`
	Choices map[string]string `json:"choices"`
}

type ConfigSyncDismissArgs struct {
	Sha string `json:"sha"`
}

type ConfigSyncRepoArgs struct {
	Path string `json:"path"`
}

type ConfigSyncWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type RevealTerminalEvent struct {
	TerminalID string `json:"terminalId"`
}

type RevealTaskEvent struct {
	TaskID string `json:"taskId"`
}

type RevealScriptRunEvent struct {
	RunID string `json:"runId"`
	Label string `json:"label"`
}

type PromptRevealEvent struct {
	ID string `json:"id"`
}

type LlmPromptsChangedEvent struct {
	Revision uint64 `json:"revision"`
}

type FilesChooseSaveArgs struct {
	DefaultName string `json:"defaultName"`
}

type FilesChooseSaveResult struct {
	Canceled bool    `json:"canceled"`
	FilePath *string `json:"filePath"`
}

type FileFilter struct {
	Name       string   `json:"name"`
	Extensions []string `json:"extensions"`
}

type FilesChooseOpenArgs struct {
	Filters []FileFilter `json:"filters,omitempty"`
	Title   string       `json:"title,omitempty"`
}

type ChosenFile struct {
	Path string `json:"path"`
	Name string `json:"name"`
	Size int64  `json:"size"`
}

type FilesChooseOpenManyResult struct {
	Canceled bool         `json:"canceled"`
	Files    []ChosenFile `json:"files"`
}

type FilesChooseOpenResult struct {
	Canceled bool        `json:"canceled"`
	File     *ChosenFile `json:"file"`
}

type FilesChooseFolderArgs struct {
	Title string `json:"title,omitempty"`
}

type FilesChooseFolderResult struct {
	Canceled bool    `json:"canceled"`
	Path     *string `json:"path"`
}

type GitCredentialPrompt struct {
	RequestID string `json:"requestId"`
	Source    string `json:"source"`
	RepoLabel string `json:"repoLabel"`
	Prompt    string `json:"prompt"`
	Masked    bool   `json:"masked"`
}

type GitCredentialProvideArgs struct {
	RequestID string  `json:"requestId"`
	Secret    *string `json:"secret"`
}

type OpenChangeRequestURLArgs struct {
	URL string `json:"url"`
}

type GitAppInitArgs struct {
	WindowKey string `json:"windowKey"`
}

type GitRepoOpenArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.RepoOpenParams `json:"params"`
}

type GitRepoCloseArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.RepoCloseParams `json:"params"`
}

type GitStatusGetArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.StatusGetParams `json:"params"`
}

type GitRefsListArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.RefsListParams `json:"params"`
}

type GitCommitDetailArgs struct {
	WindowKey string                    `json:"windowKey"`
	Params    gitrpc.CommitDetailParams `json:"params"`
}

type GitCommitFileDiffArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.CommitFileDiffParams `json:"params"`
}

type GitWorkingDetailArgs struct {
	WindowKey string                     `json:"windowKey"`
	Params    gitrpc.WorkingDetailParams `json:"params"`
}

type GitFileReadArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.FileReadParams `json:"params"`
}

type GitFileGoToTargetArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.FileGoToTargetParams `json:"params"`
}

type GitBlameLineArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.BlameLineParams `json:"params"`
}

type GitSearchRunArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.SearchRunParams `json:"params"`
}

type GitRepoSettingsGetArgs struct {
	WindowKey string                       `json:"windowKey"`
	Params    gitrpc.RepoSettingsGetParams `json:"params"`
}

type GitRepoSettingsSetArgs struct {
	WindowKey string                       `json:"windowKey"`
	Params    gitrpc.RepoSettingsSetParams `json:"params"`
}

type GitGraphStatusArgs struct {
	WindowKey string                   `json:"windowKey"`
	Params    gitrpc.GraphStatusParams `json:"params"`
}

type GitGraphLoadMoreArgs struct {
	WindowKey string                     `json:"windowKey"`
	Params    gitrpc.GraphLoadMoreParams `json:"params"`
}

type GitGraphRefreshArgs struct {
	WindowKey string                    `json:"windowKey"`
	Params    gitrpc.GraphRefreshParams `json:"params"`
}

type GitGraphReportFailureArgs struct {
	WindowKey string                          `json:"windowKey"`
	Params    gitrpc.GraphReportFailureParams `json:"params"`
}

type GitResetWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type GitReviewResolveBaseArgs struct {
	WindowKey string                         `json:"windowKey"`
	Params    gitrpc.ReviewResolveBaseParams `json:"params"`
}

type GitReviewFilesArgs struct {
	WindowKey string                   `json:"windowKey"`
	Params    gitrpc.ReviewFilesParams `json:"params"`
}

type GitReviewRemovedListArgs struct {
	WindowKey string                         `json:"windowKey"`
	Params    gitrpc.ReviewRemovedListParams `json:"params"`
}

type GitReviewRemovedDismissArgs struct {
	WindowKey string                            `json:"windowKey"`
	Params    gitrpc.ReviewRemovedDismissParams `json:"params"`
}

type GitReviewFileDiffArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.ReviewFileDiffParams `json:"params"`
}

type GitReviewSnapshotArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.ReviewSnapshotParams `json:"params"`
}

type GitReviewMarkArgs struct {
	WindowKey string                  `json:"windowKey"`
	Params    gitrpc.ReviewMarkParams `json:"params"`
}

type GitReviewMarkManyArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.ReviewMarkManyParams `json:"params"`
}

type GitReviewCommentAddArgs struct {
	WindowKey string                        `json:"windowKey"`
	Params    gitrpc.ReviewCommentAddParams `json:"params"`
}

type GitReviewCommentListArgs struct {
	WindowKey string                         `json:"windowKey"`
	Params    gitrpc.ReviewCommentListParams `json:"params"`
}

type GitReviewCommentRemoveArgs struct {
	WindowKey string                           `json:"windowKey"`
	Params    gitrpc.ReviewCommentRemoveParams `json:"params"`
}

type GitReviewCommentSetStateArgs struct {
	WindowKey string                             `json:"windowKey"`
	Params    gitrpc.ReviewCommentSetStateParams `json:"params"`
}

type GitReviewCommentReplyArgs struct {
	WindowKey string                          `json:"windowKey"`
	Params    gitrpc.ReviewCommentReplyParams `json:"params"`
}

type GitReviewCommentEditArgs struct {
	WindowKey string                         `json:"windowKey"`
	Params    gitrpc.ReviewCommentEditParams `json:"params"`
}

type GitReviewCommentClearArgs struct {
	WindowKey string                          `json:"windowKey"`
	Params    gitrpc.ReviewCommentClearParams `json:"params"`
}

type GitReviewCommentExportArgs struct {
	WindowKey string                           `json:"windowKey"`
	Params    gitrpc.ReviewCommentExportParams `json:"params"`
}

type GitCommitResolveChangeRequestsArgs struct {
	WindowKey string                                   `json:"windowKey"`
	Params    gitrpc.CommitResolveChangeRequestsParams `json:"params"`
}

type GitBranchResolveChangeRequestArgs struct {
	WindowKey string                                  `json:"windowKey"`
	Params    gitrpc.BranchResolveChangeRequestParams `json:"params"`
}

type GitBranchChangeRequestIndexArgs struct {
	WindowKey string                                `json:"windowKey"`
	Params    gitrpc.BranchChangeRequestIndexParams `json:"params"`
}

type GitBranchSyncChangeRequestsArgs struct {
	WindowKey string                                `json:"windowKey"`
	Params    gitrpc.BranchSyncChangeRequestsParams `json:"params"`
}

type GitGitHostInfoArgs struct {
	WindowKey string                   `json:"windowKey"`
	Params    gitrpc.GitHostInfoParams `json:"params"`
}

type GitChangeRequestBrowserUrlArgs struct {
	WindowKey string                               `json:"windowKey"`
	Params    gitrpc.ChangeRequestBrowserUrlParams `json:"params"`
}

type GitChangeRequestReviewStateArgs struct {
	WindowKey string                                `json:"windowKey"`
	Params    gitrpc.ChangeRequestReviewStateParams `json:"params"`
}

type GitChangeRequestSubmitReviewArgs struct {
	WindowKey string                                 `json:"windowKey"`
	Params    gitrpc.ChangeRequestSubmitReviewParams `json:"params"`
}

type GitChangeRequestCommentArgs struct {
	WindowKey string                            `json:"windowKey"`
	Params    gitrpc.ChangeRequestCommentParams `json:"params"`
}

type GitChangeRequestLineCommentArgs struct {
	WindowKey string                                `json:"windowKey"`
	Params    gitrpc.ChangeRequestLineCommentParams `json:"params"`
}

type GitPreflightCheckoutArgs struct {
	WindowKey string                         `json:"windowKey"`
	Params    gitrpc.PreflightCheckoutParams `json:"params"`
}

type GitStashListArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.StashListParams `json:"params"`
}

type GitStashShowArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.StashShowParams `json:"params"`
}

type GitPreflightStashBranchArgs struct {
	WindowKey string                            `json:"windowKey"`
	Params    gitrpc.PreflightStashBranchParams `json:"params"`
}

type GitOpRunArgs struct {
	WindowKey string             `json:"windowKey"`
	Params    gitrpc.OpRunParams `json:"params"`
}

type GitRemotePullPreflightArgs struct {
	WindowKey string                           `json:"windowKey"`
	Params    gitrpc.RemotePullPreflightParams `json:"params"`
}

type GitRemotePushPreflightArgs struct {
	WindowKey string                           `json:"windowKey"`
	Params    gitrpc.RemotePushPreflightParams `json:"params"`
}

type GitRemoteRunArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.RemoteRunParams `json:"params"`
}

type GitRemoteCancelArgs struct {
	WindowKey string                    `json:"windowKey"`
	Params    gitrpc.RemoteCancelParams `json:"params"`
}

type GitWorktreeListArgs struct {
	WindowKey string                    `json:"windowKey"`
	Params    gitrpc.WorktreeListParams `json:"params"`
}

type GitPreflightWorktreeAddArgs struct {
	WindowKey string                            `json:"windowKey"`
	Params    gitrpc.PreflightWorktreeAddParams `json:"params"`
}

type GitPreflightWorktreeRemoveArgs struct {
	WindowKey string                               `json:"windowKey"`
	Params    gitrpc.PreflightWorktreeRemoveParams `json:"params"`
}

type HostView struct {
	ID              string          `json:"id"`
	Name            string          `json:"name"`
	Kind            string          `json:"kind"`
	Image           hosts.ImageSpec `json:"image"`
	SeedDepth       *int            `json:"seedDepth"`
	State           string          `json:"state"`
	Reason          string          `json:"reason"`
	RunnerVersion   string          `json:"runnerVersion"`
	RecreatePending bool            `json:"recreatePending"`
	Remote          bool            `json:"remote"`
}

type HostOpView struct {
	OpID      uint   `json:"opId"`
	Op        string `json:"op"`
	RepoID    string `json:"repoId"`
	Branch    string `json:"branch"`
	State     string `json:"state"`
	Reason    string `json:"reason"`
	Replayed  bool   `json:"replayed"`
	CreatedMs int64  `json:"createdMs"`
	DoneMs    int64  `json:"doneMs"`
}

type HostFieldsArgs struct {
	Name      string          `json:"name"`
	Image     hosts.ImageSpec `json:"image"`
	SeedDepth *int            `json:"seedDepth"`
}

type UpdateHostArgs struct {
	ID string `json:"id"`
	HostFieldsArgs
}

type HostIDArgs struct {
	ID string `json:"id"`
}

type KeepAwakeStatus struct {
	Manual    bool   `json:"manual"`
	Supported bool   `json:"supported"`
	Error     string `json:"error"`
}

type KeepAwakeSetManualArgs struct {
	Enabled bool `json:"enabled"`
}

type LayoutSetArgs struct {
	Patch model.LayoutPatch `json:"patch"`
}

type LifecycleSetUnsavedArgs struct {
	WindowKey string `json:"windowKey"`
	Count     int    `json:"count"`
}

type LifecycleWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type LifecycleFlushedArgs struct {
	WindowKey string `json:"windowKey"`
}

type LifecycleWindowFlushedArgs struct {
	WindowKey string `json:"windowKey"`
}

type LifecycleConfirmQuitArgs struct {
	Work string `json:"work"`
}

type LinkOpenExternalArgs struct {
	URL string `json:"url"`
}

type MobileNetwork struct {
	Interface string `json:"interface"`
	Address   string `json:"address"`
	Subnet    string `json:"subnet"`
	RouterIP  string `json:"routerIp"`
	RouterMAC string `json:"routerMac"`
}

type MobileStatus struct {
	Enabled    bool           `json:"enabled"`
	Running    bool           `json:"running"`
	Port       int            `json:"port"`
	AppURL     string         `json:"appUrl"`
	AgentInput bool           `json:"agentInput"`
	Error      string         `json:"error"`
	StopReason string         `json:"stopReason"`
	StopDetail string         `json:"stopDetail"`
	Current    *MobileNetwork `json:"current"`
	Trusted    *MobileNetwork `json:"trusted"`
	TrustedAt  int64          `json:"trustedAt"`
}

type MobilePairingRequest struct {
	RequestID   string `json:"requestId"`
	ClientID    string `json:"clientId"`
	Label       string `json:"label"`
	Code        string `json:"code"`
	RemoteIP    string `json:"remoteIp"`
	UserAgent   string `json:"userAgent"`
	ExpiresAtMs int64  `json:"expiresAtMs"`
}

type MobilePairingSnapshot struct {
	Pending *MobilePairingRequest `json:"pending"`
	Queued  int                   `json:"queued"`
}

type MobilePairingActionResult struct {
	Result string `json:"result"`
}

type MobileLaunchOpenedArgs struct {
	TerminalID string `json:"terminalId"`
	Error      string `json:"error"`
}

type MobileSetEnabledArgs struct {
	Enabled bool `json:"enabled"`
}

type MobileSetAgentInputArgs struct {
	Enabled bool `json:"enabled"`
}

type MobileDevicePermissionsArgs struct {
	ID         string `json:"id"`
	Write      bool   `json:"write"`
	AgentInput bool   `json:"agentInput"`
}

type MobileReclaimArgs struct {
	TerminalID string `json:"terminalId"`
	Cols       int    `json:"cols"`
	Rows       int    `json:"rows"`
}

type MobileSetPortArgs struct {
	Port int `json:"port"`
}

type MobileIDArgs struct {
	ID string `json:"id"`
}

type OpenedFilesTerminalResolveArgs struct {
	TerminalID  string   `json:"terminalId"`
	FallbackCwd string   `json:"fallbackCwd"`
	Paths       []string `json:"paths"`
}

type OpenedFilesTerminalResolveResult struct {
	Paths []string `json:"paths"`
}

type OpenedFilesTerminalOpenArgs struct {
	TerminalID  string `json:"terminalId"`
	FallbackCwd string `json:"fallbackCwd"`
	Path        string `json:"path"`
	Line        int    `json:"line"`
	Col         int    `json:"col"`
}

type OpenedFilesPendingArgs struct {
	WindowKey string `json:"windowKey"`
}

type OpenedFilesReadArgs struct {
	Path string `json:"path"`
}

type OpenedFilesWriteArgs struct {
	Path     string `json:"path"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type OpenedFilesWindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type OpsRecentArgs struct {
	Limit int `json:"limit"`
}

type OpsCancelArgs struct {
	OpID string `json:"opId"`
}

type ProofSessionArgs struct {
	SessionID string `json:"sessionId"`
}

type ProofRevArgs struct {
	SessionID string `json:"sessionId"`
	Rev       int    `json:"rev"`
}

type ProofStepArgs struct {
	SessionID string `json:"sessionId"`
	Rev       int    `json:"rev"`
	Ordinal   int    `json:"ordinal"`
}

type ProofSetViewStateArgs struct {
	SessionID string          `json:"sessionId"`
	Rev       int             `json:"rev"`
	Ordinal   int             `json:"ordinal"`
	State     proof.ViewState `json:"state"`
}

type ProofOpenArgs struct {
	TaskID string `json:"taskId"`
	Slug   string `json:"slug"`
}

type ProofOpenResult struct {
	Key    string `json:"key"`
	Opened bool   `json:"opened"`
}

type ProofWindowKeyArgs struct {
	Key string `json:"key"`
}

type ProofWindowTarget struct {
	SessionID *string `json:"sessionId"`
}

type ProofShotClipboard struct {
	MultiImage bool `json:"multiImage"`
}

type ProofShotClipResult struct {
	ID string `json:"id"`
}

type ProofAddShotClipArgs struct {
	ClipID    string `json:"clipId"`
	Filename  string `json:"filename"`
	PngBase64 string `json:"pngBase64"`
}

type ProofShotClipArgs struct {
	ClipID string `json:"clipId"`
}

type ProofCommitShotClipResult struct {
	Count int `json:"count"`
}

type ProofShotLocation struct {
	Path   string `json:"path"`
	Custom bool   `json:"custom"`
	Exists bool   `json:"exists"`
}

type ProofChooseShotLocationResult struct {
	Canceled bool              `json:"canceled"`
	Location ProofShotLocation `json:"location"`
}

type ProofOpenShotFolderArgs struct {
	SessionName string `json:"sessionName"`
}

type ProofShotFolderResult struct {
	ID   string `json:"id"`
	Path string `json:"path"`
}

type ProofSavePngToArgs struct {
	FolderID  string `json:"folderId"`
	Filename  string `json:"filename"`
	PngBase64 string `json:"pngBase64"`
}

type ProofSavePngToResult struct {
	Path string `json:"path"`
}

type ProofShotFolderArgs struct {
	FolderID string `json:"folderId"`
}

type ReviewAgentMove struct {
	SessionID  string       `json:"sessionId"`
	TerminalID string       `json:"terminalId"`
	Terminal   *TabTerminal `json:"terminal"`
}

type OpenReviewWindowArgs struct {
	BranchID  string           `json:"branchId"`
	WindowKey string           `json:"windowKey"`
	Agent     *ReviewAgentMove `json:"agent"`
}

type ReviewWindowResult struct {
	Opened     bool `json:"opened"`
	AgentMoved bool `json:"agentMoved"`
}

type ReviewAgentArrival struct {
	TerminalID string       `json:"terminalId"`
	Cwd        string       `json:"cwd"`
	Terminal   *TabTerminal `json:"terminal,omitempty"`
}

type ReturnReviewAgentArgs struct {
	WindowKey  string       `json:"windowKey"`
	TerminalID string       `json:"terminalId"`
	Terminal   *TabTerminal `json:"terminal"`
}

type SettingsSetArgs struct {
	Patch model.SettingsPatch `json:"patch"`
}

type TabsListArgs struct {
	WindowKey string `json:"windowKey"`
}

type TabsSaveArgs struct {
	WindowKey string            `json:"windowKey"`
	Tabs      []model.TabRecord `json:"tabs"`
	// PrivateIDs are open tabs the window keeps out of storage.
	PrivateIDs []string `json:"privateIds,omitempty"`
}

type TabDrop struct {
	ClientX     float64 `json:"clientX"`
	ClientY     float64 `json:"clientY"`
	GrabX       float64 `json:"grabX"`
	GrabY       float64 `json:"grabY"`
	InnerWidth  float64 `json:"innerWidth"`
	InnerHeight float64 `json:"innerHeight"`
}

type TabTerminal struct {
	Snapshot string `json:"snapshot"`
	Cols     int    `json:"cols"`
	Rows     int    `json:"rows"`
	Status   string `json:"status"`
	ExitCode *int   `json:"exitCode,omitempty"`
	Error    string `json:"error,omitempty"`
	Shell    string `json:"shell"`
}

type TabsMoveArgs struct {
	WindowKey string       `json:"windowKey"`
	Tabs      []TabInbound `json:"tabs"`
	Target    string       `json:"target"`
	NewWindow bool         `json:"newWindow"`
	Drop      *TabDrop     `json:"drop"`
}

type TabsMoveResult struct {
	WindowKey string `json:"windowKey"`
	Created   bool   `json:"created"`
}

type TabInbound struct {
	Tab       model.TabRecord `json:"tab"`
	Incognito bool            `json:"incognito"`
	Terminal  *TabTerminal    `json:"terminal,omitempty"`
	Focus     bool            `json:"focus"`
}

type TabWindowTarget struct {
	Key    string `json:"key"`
	Number int    `json:"number"`
}

type TabCaps struct {
	DragOut bool `json:"dragOut"`
}

type UpdateStatus struct {
	UpdateAvailable bool   `json:"updateAvailable"`
	CurrentVersion  string `json:"currentVersion"`
	TargetVersion   string `json:"targetVersion"`
	NewestVersion   string `json:"newestVersion"`
	InstallLogPath  string `json:"installLogPath"`
}

type WindowOpenLaunchEvent struct {
	Launch     adewire.Launch `json:"launch"`
	TaskID     string         `json:"taskId"`
	BranchID   string         `json:"branchId"`
	Background bool           `json:"background,omitempty"`
}

type WorkHostArgs struct {
	Host string `json:"host"`
}

type CustomScriptsCreateArgs = scripts.CreateArgs

type CustomScriptsDeleteArgs = scripts.DeleteArgs

type CustomScriptsFileArgs = scripts.FileArgs

type CustomScriptsFormArgs = scripts.FormArgs

type CustomScriptsSaveFileArgs = scripts.SaveFileArgs

type CustomScriptsSetSecretsArgs = scripts.SetSecretsArgs

type CustomScriptsSetScheduleTargetArgs = scripts.SetScheduleTargetArgs

type CustomScriptsReorderArgs = scripts.ReorderArgs

type CustomScriptsReorderCollectionsArgs = scripts.ReorderCollectionsArgs

type CustomScriptsMoveArgs = scripts.MoveArgs

type CustomScriptsRenameCollectionArgs = scripts.RenameCollectionArgs

type CustomScriptsDeleteCollectionArgs = scripts.DeleteCollectionArgs

const ChannelAgentContextChanged = "kira:agentContext:changed"
const ChannelAgentSettingsChanged = "kira:agentSettings:changed"
const ChannelAgentUsage = "kira:agent:usage"
const CaptureWindowKeyPrefix = "capture-"
const ChannelCaptureItem = "kira:capture:item"
const ChannelCaptureStatus = "kira:capture:status"
const CaptureKindChangeRequest = "changeRequest"
const CaptureKindIssue = "issue"
const CaptureKindText = "text"
const CaptureKindEmpty = "empty"
const ToolKindHost = "host"
const ChannelConfigSyncChanged = "kira:configSync:changed"
const ChannelCodeSearch = "kira:code:search"
const ChannelMobilePairing = "kira:mobile:pairing"
const ChannelMobileDevices = "kira:mobile:devices"
const ChannelMobileStatus = "kira:mobile:status"
const ChannelMobileOpenLaunch = "kira:mobile:openLaunch"
const ChannelMobileTerminals = "kira:mobile:terminals"
const ChannelHostsChanged = "kira:hosts:changed"
const ChannelCustomScriptsChanged = "kira:customScripts:changed"
const ChannelGitCredential = "kira:git:credential"
const ChannelSettingsChanged = "kira:settings:changed"
const ChannelLayoutChanged = "kira:layout:changed"
const ChannelFlushBeforeClose = "kira:app:flushBeforeClose"
const ChannelWindowFlushBeforeClose = "kira:window:flushBeforeClose"
const ChannelTabsInbound = "kira:tabs:inbound"
const ChannelWindowsChanged = "kira:windows:changed"
const ChannelTerminal = "kira:terminal:data"
const ChannelAgentSessions = "kira:agent:sessions"
const ChannelAgentEvent = "kira:agent:event"
const ChannelAgentRevealTerminal = "kira:agent:revealTerminal"
const ChannelAgentRevealTask = "kira:agent:revealTask"
const ChannelAgentRevealScriptRun = "kira:agent:revealScriptRun"
const ChannelOpenSettings = "kira:menu:openSettings"
const ChannelCheckForUpdates = "kira:menu:checkForUpdates"
const ChannelToggleProjectPanel = "kira:menu:toggleProjectPanel"
const ChannelTabNext = "kira:menu:tabNext"
const ChannelTabPrev = "kira:menu:tabPrev"
const ChannelTabClose = "kira:menu:tabClose"
const ChannelKeepAwake = "kira:keepAwake:changed"
const ChannelAppMetrics = "kira:app:metrics"
const ChannelCommandPalette = "kira:menu:commandPalette"
const ChannelViewFind = "kira:menu:viewFind"
const ChannelReviewCode = "kira:menu:reviewCode"
const ChannelNew = "kira:menu:new"
const ChannelNewAlternate = "kira:menu:newAlternate"
const ChannelImport = "kira:menu:import"
const ChannelApiEnvironments = "kira:menu:apiEnvironments"
const ChannelToggleOperationsPanel = "kira:menu:toggleOperationsPanel"
const ChannelOpUpdate = "kira:op:update"
const ChannelOpBatch = "kira:op:batch"
const ChannelApprovalsChanged = "kira:approvals:changed"
const GitEventPrefix = "kira:git:"
const GitGraphStreamName = "gitgraph"
const QuitWorkStop = "stop"
const QuitWorkKeep = "keep"
const ChannelLlmPromptsChanged = "kira:llmPrompts:changed"
const ChannelPromptsChanged = "kira:prompts:changed"
const ChannelPromptsReveal = "kira:prompts:reveal"
const ChannelProofChanged = "kira:proof:changed"
const ChannelRepoConfigChanged = "kira:repoConfig:changed"
const ChannelScriptRunsChanged = "kira:scriptRuns:changed"
const ChannelScriptRunLog = "kira:scriptRunLog:appended"
