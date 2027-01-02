// Package api calls the backend's bound services over the wire.
package api

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentcfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentctx"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsvc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/docker"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filesearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/llmprompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/metrics"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/mobileterm"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/sessionrestore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/shell"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/windowsvc"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// Caller sends one bound call and decodes its result into result, unless that is nil.
type Caller interface {
	Call(ctx context.Context, method string, args []any, result any) error
	// Broke ends the test for a failed call whose method has no error to report it.
	Broke(err error)
}

// Services has the backend's bound services: the block's are generated, the rest are kept here.
type Services struct {
	BlockServices
	AdeTask          *AdeTaskService
	AgentContextSvc  *AgentContextService
	AgentNotifySvc   *AgentNotifyService
	AgentPortSvc     *AgentPortService
	AgentSvc         *AgentService
	AgentSettingsSvc *AgentSettingsService
	AgentUsageSvc    *AgentUsageService
	App              *AppService
	ApprovalsSvc     *ApprovalsService
	Capture          *CaptureService
	CodeWorkspace    *CodeWorkspaceService
	ConfigSyncSvc    *ConfigSyncService
	CustomScripts    *CustomScriptsService
	Docker           *DockerService
	FileHandlersSvc  *FileHandlersService
	Files            *FilesService
	GitCredential    *GitCredentialService
	GitHost          *GitHostService
	GitSvc           *GitService
	HostsSvc         *HostsService
	KeepAwake        *KeepAwakeService
	Layout           *LayoutService
	Lifecycle        *LifecycleService
	Link             *LinkService
	LlmPromptsSvc    *LlmPromptsService
	Mobile           *MobileAccessService
	OpenedFilesSvc   *OpenedFilesService
	Ops              *OpsService
	PromptsSvc       *PromptsService
	Proof            *ProofService
	RepoConfigSvc    *RepoConfigService
	ScriptRuns       *ScriptRunsService
	SessionRestore   *SessionRestoreService
	Settings         *SettingsService
	Tabs             *TabsService
	Terminal         *TerminalService
	Update           *UpdateService
	WindowsSvc       *WindowsService
	WorkSvc          *WorkService
	// Test is the service only a test build binds.
	Test *Test
}

// New returns the services of one connection.
func New(c Caller) *Services {
	return &Services{
		BlockServices:    newBlockServices(c),
		AdeTask:          &AdeTaskService{c: c},
		AgentContextSvc:  &AgentContextService{c: c},
		AgentNotifySvc:   &AgentNotifyService{c: c},
		AgentPortSvc:     &AgentPortService{c: c},
		AgentSvc:         &AgentService{c: c},
		AgentSettingsSvc: &AgentSettingsService{c: c},
		AgentUsageSvc:    &AgentUsageService{c: c},
		App:              &AppService{c: c},
		ApprovalsSvc:     &ApprovalsService{c: c},
		Capture:          &CaptureService{c: c},
		CodeWorkspace:    &CodeWorkspaceService{c: c},
		ConfigSyncSvc:    &ConfigSyncService{c: c},
		CustomScripts:    &CustomScriptsService{c: c},
		Docker:           &DockerService{c: c},
		FileHandlersSvc:  &FileHandlersService{c: c},
		Files:            &FilesService{c: c},
		GitCredential:    &GitCredentialService{c: c},
		GitHost:          &GitHostService{c: c},
		GitSvc:           &GitService{c: c},
		HostsSvc:         &HostsService{c: c},
		KeepAwake:        &KeepAwakeService{c: c},
		Layout:           &LayoutService{c: c},
		Lifecycle:        &LifecycleService{c: c},
		Link:             &LinkService{c: c},
		LlmPromptsSvc:    &LlmPromptsService{c: c},
		Mobile:           &MobileAccessService{c: c},
		OpenedFilesSvc:   &OpenedFilesService{c: c},
		Ops:              &OpsService{c: c},
		PromptsSvc:       &PromptsService{c: c},
		Proof:            &ProofService{c: c},
		RepoConfigSvc:    &RepoConfigService{c: c},
		ScriptRuns:       &ScriptRunsService{c: c},
		SessionRestore:   &SessionRestoreService{c: c},
		Settings:         &SettingsService{c: c},
		Tabs:             &TabsService{c: c},
		Terminal:         &TerminalService{c: c},
		Update:           &UpdateService{c: c},
		WindowsSvc:       &WindowsService{c: c},
		WorkSvc:          &WorkService{c: c},
		Test:             &Test{c: c},
	}
}

// AdeTaskService is the bound service of that name.
type AdeTaskService struct{ c Caller }

func (s *AdeTaskService) AckSandboxDenial(ctx context.Context, args adewire.AckSandboxDenialArgs) error {
	return s.c.Call(ctx, "AdeTaskService.AckSandboxDenial", []any{args}, nil)
}

func (s *AdeTaskService) AddExistingBranch(ctx context.Context, args adewire.AddExistingBranchArgs) (adewire.AddExistingBranchResult, error) {
	var out adewire.AddExistingBranchResult
	err := s.c.Call(ctx, "AdeTaskService.AddExistingBranch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AddFolder(ctx context.Context, args adewire.FolderArgs) (adewire.FolderImportResult, error) {
	var out adewire.FolderImportResult
	err := s.c.Call(ctx, "AdeTaskService.AddFolder", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AddHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.AddExistingBranchResult, error) {
	var out adewire.AddExistingBranchResult
	err := s.c.Call(ctx, "AdeTaskService.AddHostLink", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AddLink(ctx context.Context, args adewire.AddLinkArgs) (adewire.LinkResult, error) {
	var out adewire.LinkResult
	err := s.c.Call(ctx, "AdeTaskService.AddLink", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AddNote(ctx context.Context, args adewire.AddNoteArgs) (adewire.Handover, error) {
	var out adewire.Handover
	err := s.c.Call(ctx, "AdeTaskService.AddNote", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AddTaskRepo(ctx context.Context, args adewire.AddTaskRepoArgs) (adewire.Branch, error) {
	var out adewire.Branch
	err := s.c.Call(ctx, "AdeTaskService.AddTaskRepo", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ArchiveRisk(ctx context.Context, args adewire.TaskArgs) (adewire.ArchiveRisk, error) {
	var out adewire.ArchiveRisk
	err := s.c.Call(ctx, "AdeTaskService.ArchiveRisk", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ArchiveTask(ctx context.Context, args adewire.ArchiveTaskArgs) error {
	return s.c.Call(ctx, "AdeTaskService.ArchiveTask", []any{args}, nil)
}

func (s *AdeTaskService) ArchivedTask(ctx context.Context, args adewire.TaskArgs) (adewire.ArchivedTask, error) {
	var out adewire.ArchivedTask
	err := s.c.Call(ctx, "AdeTaskService.ArchivedTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Artifacts(ctx context.Context, args adewire.TaskArgs) (adewire.ArtifactsResult, error) {
	var out adewire.ArtifactsResult
	err := s.c.Call(ctx, "AdeTaskService.Artifacts", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AskOrchestrator(ctx context.Context, args adewire.AskArgs) (adewire.AskResult, error) {
	var out adewire.AskResult
	err := s.c.Call(ctx, "AdeTaskService.AskOrchestrator", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) AttachWorktree(ctx context.Context, args adewire.AttachWorktreeArgs) error {
	return s.c.Call(ctx, "AdeTaskService.AttachWorktree", []any{args}, nil)
}

func (s *AdeTaskService) BeginMerge(ctx context.Context, args adewire.BeginMergeArgs) error {
	return s.c.Call(ctx, "AdeTaskService.BeginMerge", []any{args}, nil)
}

func (s *AdeTaskService) Board(ctx context.Context) (adewire.Board, error) {
	var out adewire.Board
	err := s.c.Call(ctx, "AdeTaskService.Board", nil, &out)
	return out, err
}

func (s *AdeTaskService) CandidateBranches(ctx context.Context, args adewire.CandidateBranchesArgs) (adewire.CandidateBranchesResult, error) {
	var out adewire.CandidateBranchesResult
	err := s.c.Call(ctx, "AdeTaskService.CandidateBranches", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) CaptureTask(ctx context.Context, args adewire.CaptureTaskArgs) (adewire.Task, error) {
	var out adewire.Task
	err := s.c.Call(ctx, "AdeTaskService.CaptureTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ChangeRequests(ctx context.Context) (adewire.ChangeRequestsResult, error) {
	var out adewire.ChangeRequestsResult
	err := s.c.Call(ctx, "AdeTaskService.ChangeRequests", nil, &out)
	return out, err
}

func (s *AdeTaskService) CloseSession(ctx context.Context, args adewire.CloseSessionArgs) error {
	return s.c.Call(ctx, "AdeTaskService.CloseSession", []any{args}, nil)
}

func (s *AdeTaskService) CreateTask(ctx context.Context, args adewire.CreateTaskArgs) (adewire.Task, error) {
	var out adewire.Task
	err := s.c.Call(ctx, "AdeTaskService.CreateTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) DbAudit(ctx context.Context, args adewire.DbAuditArgs) (adewire.DbAuditResult, error) {
	var out adewire.DbAuditResult
	err := s.c.Call(ctx, "AdeTaskService.DbAudit", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) DetailsFolder(ctx context.Context, args adewire.TaskArgs) (adewire.DetailsFolder, error) {
	var out adewire.DetailsFolder
	err := s.c.Call(ctx, "AdeTaskService.DetailsFolder", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) DismissFoundLink(ctx context.Context, args adewire.DismissFoundLinkArgs) error {
	return s.c.Call(ctx, "AdeTaskService.DismissFoundLink", []any{args}, nil)
}

func (s *AdeTaskService) DismissPanelEdits(ctx context.Context, args adewire.TaskArgs) error {
	return s.c.Call(ctx, "AdeTaskService.DismissPanelEdits", []any{args}, nil)
}

func (s *AdeTaskService) EditLink(ctx context.Context, args adewire.EditLinkArgs) (adewire.LinkResult, error) {
	var out adewire.LinkResult
	err := s.c.Call(ctx, "AdeTaskService.EditLink", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) EndMerge(ctx context.Context, args adewire.BranchArgs) error {
	return s.c.Call(ctx, "AdeTaskService.EndMerge", []any{args}, nil)
}

func (s *AdeTaskService) FilesWindowTarget(ctx context.Context, args adewire.WindowKeyArgs) (*adewire.TaskFilesWindowTarget, error) {
	var out *adewire.TaskFilesWindowTarget
	err := s.c.Call(ctx, "AdeTaskService.FilesWindowTarget", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) FocusSession(ctx context.Context, args adewire.FocusSessionArgs) (bool, error) {
	var out bool
	err := s.c.Call(ctx, "AdeTaskService.FocusSession", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ForcePush(ctx context.Context, args adewire.BranchArgs) (adewire.ForcePushResult, error) {
	var out adewire.ForcePushResult
	err := s.c.Call(ctx, "AdeTaskService.ForcePush", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ForwardPanelEdits(ctx context.Context, args adewire.TaskArgs) (adewire.PanelForwardResult, error) {
	var out adewire.PanelForwardResult
	err := s.c.Call(ctx, "AdeTaskService.ForwardPanelEdits", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ForwardReviewComments(ctx context.Context, args adewire.ForwardReviewArgs) (adewire.ForwardReviewResult, error) {
	var out adewire.ForwardReviewResult
	err := s.c.Call(ctx, "AdeTaskService.ForwardReviewComments", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Handovers(ctx context.Context, args adewire.TaskArgs) (adewire.HandoversResult, error) {
	var out adewire.HandoversResult
	err := s.c.Call(ctx, "AdeTaskService.Handovers", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) History(ctx context.Context) (adewire.HistoryResult, error) {
	var out adewire.HistoryResult
	err := s.c.Call(ctx, "AdeTaskService.History", nil, &out)
	return out, err
}

func (s *AdeTaskService) HostProviders(ctx context.Context) (githost.Providers, error) {
	var out githost.Providers
	err := s.c.Call(ctx, "AdeTaskService.HostProviders", nil, &out)
	return out, err
}

func (s *AdeTaskService) ImportPlaybook(ctx context.Context, args adewire.ImportPlaybookArgs) (adewire.PlaybookEntry, error) {
	var out adewire.PlaybookEntry
	err := s.c.Call(ctx, "AdeTaskService.ImportPlaybook", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) MarkSessionSeen(ctx context.Context, args adewire.MarkSessionSeenArgs) (bool, error) {
	var out bool
	err := s.c.Call(ctx, "AdeTaskService.MarkSessionSeen", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) NewPlaybook(ctx context.Context, args adewire.NewPlaybookArgs) (adewire.PlaybookEntry, error) {
	var out adewire.PlaybookEntry
	err := s.c.Call(ctx, "AdeTaskService.NewPlaybook", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) OpenFilesWindow(ctx context.Context, args adewire.FilesWindowArgs) (bool, error) {
	var out bool
	err := s.c.Call(ctx, "AdeTaskService.OpenFilesWindow", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) OpenReviewWindow(ctx context.Context, args bridge.OpenReviewWindowArgs) (bridge.ReviewWindowResult, error) {
	var out bridge.ReviewWindowResult
	err := s.c.Call(ctx, "AdeTaskService.OpenReviewWindow", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) PanelForward(ctx context.Context, args adewire.TaskArgs) (adewire.PanelForward, error) {
	var out adewire.PanelForward
	err := s.c.Call(ctx, "AdeTaskService.PanelForward", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) PlaybookText(ctx context.Context, args adewire.FileNameArgs) (adewire.PlaybookText, error) {
	var out adewire.PlaybookText
	err := s.c.Call(ctx, "AdeTaskService.PlaybookText", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReadLinkText(ctx context.Context, args adewire.LinkTextArgs) (adewire.LinkReading, error) {
	var out adewire.LinkReading
	err := s.c.Call(ctx, "AdeTaskService.ReadLinkText", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReadLog(ctx context.Context, args adewire.ReadLogArgs) (adewire.LogPage, error) {
	var out adewire.LogPage
	err := s.c.Call(ctx, "AdeTaskService.ReadLog", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RebasePreview(ctx context.Context, args adewire.OntoArgs) (adewire.RebasePreview, error) {
	var out adewire.RebasePreview
	err := s.c.Call(ctx, "AdeTaskService.RebasePreview", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RecordMerge(ctx context.Context, args adewire.RecordMergeArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RecordMerge", []any{args}, nil)
}

func (s *AdeTaskService) Refresh(ctx context.Context, args adewire.RefreshArgs) (adewire.RefreshResult, error) {
	var out adewire.RefreshResult
	err := s.c.Call(ctx, "AdeTaskService.Refresh", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RemoveArtifact(ctx context.Context, args adewire.RemoveArtifactArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RemoveArtifact", []any{args}, nil)
}

func (s *AdeTaskService) RemoveFolder(ctx context.Context, args adewire.PathArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RemoveFolder", []any{args}, nil)
}

func (s *AdeTaskService) RemoveTaskBranch(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RemoveTaskBranch", []any{args}, nil)
}

func (s *AdeTaskService) RemoveTaskRepo(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RemoveTaskRepo", []any{args}, nil)
}

func (s *AdeTaskService) RepoBranches(ctx context.Context, args adewire.RepoBranchesArgs) (adewire.RepoBranches, error) {
	var out adewire.RepoBranches
	err := s.c.Call(ctx, "AdeTaskService.RepoBranches", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Repos(ctx context.Context) (adewire.ReposResult, error) {
	var out adewire.ReposResult
	err := s.c.Call(ctx, "AdeTaskService.Repos", nil, &out)
	return out, err
}

func (s *AdeTaskService) RequiredServices(ctx context.Context, args adewire.TaskArgs) (adewire.RequiredServices, error) {
	var out adewire.RequiredServices
	err := s.c.Call(ctx, "AdeTaskService.RequiredServices", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ResolveHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.HostLinkTarget, error) {
	var out adewire.HostLinkTarget
	err := s.c.Call(ctx, "AdeTaskService.ResolveHostLink", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RestartSession(ctx context.Context, args adewire.RestartSessionArgs) (adewire.Launch, error) {
	var out adewire.Launch
	err := s.c.Call(ctx, "AdeTaskService.RestartSession", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RestoreTask(ctx context.Context, args adewire.TaskArgs) (adewire.Task, error) {
	var out adewire.Task
	err := s.c.Call(ctx, "AdeTaskService.RestoreTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) RetrySetup(ctx context.Context, args adewire.BranchArgs) error {
	return s.c.Call(ctx, "AdeTaskService.RetrySetup", []any{args}, nil)
}

func (s *AdeTaskService) ReturnReviewAgent(ctx context.Context, args bridge.ReturnReviewAgentArgs) error {
	return s.c.Call(ctx, "AdeTaskService.ReturnReviewAgent", []any{args}, nil)
}

func (s *AdeTaskService) ReviewAgentTake(ctx context.Context, args adewire.WindowKeyArgs) (*bridge.ReviewAgentArrival, error) {
	var out *bridge.ReviewAgentArrival
	err := s.c.Call(ctx, "AdeTaskService.ReviewAgentTake", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewFetch(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewFetchResult, error) {
	var out adewire.ReviewFetchResult
	err := s.c.Call(ctx, "AdeTaskService.ReviewFetch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewForwardText(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewForwardText, error) {
	var out adewire.ReviewForwardText
	err := s.c.Call(ctx, "AdeTaskService.ReviewForwardText", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewSync(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewSync, error) {
	var out adewire.ReviewSync
	err := s.c.Call(ctx, "AdeTaskService.ReviewSync", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewUpdateLocal(ctx context.Context, args adewire.ReviewUpdateLocalArgs) (adewire.ReviewSync, error) {
	var out adewire.ReviewSync
	err := s.c.Call(ctx, "AdeTaskService.ReviewUpdateLocal", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWindowTarget(ctx context.Context, args adewire.WindowKeyArgs) (*adewire.ReviewWindowTarget, error) {
	var out *adewire.ReviewWindowTarget
	err := s.c.Call(ctx, "AdeTaskService.ReviewWindowTarget", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorking(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewWorking, error) {
	var out adewire.ReviewWorking
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorking", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingCommentAdd(ctx context.Context, args adewire.ReviewWorkingCommentAddArgs) (gitsession.CommentEntry, error) {
	var out gitsession.CommentEntry
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingCommentAdd", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingComments(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewWorkingCommentsResult, error) {
	var out adewire.ReviewWorkingCommentsResult
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingComments", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingDiff(ctx context.Context, args adewire.ReviewWorkingDiffArgs) (codeworkspace.DiffContent, error) {
	var out codeworkspace.DiffContent
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingDiff", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingFile(ctx context.Context, args adewire.ReviewWorkingDiffArgs) (adewire.ReviewWorkingFileReview, error) {
	var out adewire.ReviewWorkingFileReview
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingFile", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingMark(ctx context.Context, args adewire.ReviewWorkingMarkArgs) (adewire.ReviewWorkingMarkResult, error) {
	var out adewire.ReviewWorkingMarkResult
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingMark", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ReviewWorkingStamp(ctx context.Context, args adewire.ReviewWorkingStampArgs) (adewire.ReviewWorkingStamp, error) {
	var out adewire.ReviewWorkingStamp
	err := s.c.Call(ctx, "AdeTaskService.ReviewWorkingStamp", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) SavePlaybook(ctx context.Context, args adewire.SavePlaybookArgs) (adewire.PlaybookEntry, error) {
	var out adewire.PlaybookEntry
	err := s.c.Call(ctx, "AdeTaskService.SavePlaybook", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Send(ctx context.Context, args adewire.SendArgs) error {
	return s.c.Call(ctx, "AdeTaskService.Send", []any{args}, nil)
}

func (s *AdeTaskService) SessionLastMessage(ctx context.Context, args adewire.SessionLastMessageArgs) (adewire.SessionLastMessageResult, error) {
	var out adewire.SessionLastMessageResult
	err := s.c.Call(ctx, "AdeTaskService.SessionLastMessage", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Sessions(ctx context.Context) (adewire.SessionsResult, error) {
	var out adewire.SessionsResult
	err := s.c.Call(ctx, "AdeTaskService.Sessions", nil, &out)
	return out, err
}

func (s *AdeTaskService) SetBranchBase(ctx context.Context, args adewire.SetBranchBaseArgs) error {
	return s.c.Call(ctx, "AdeTaskService.SetBranchBase", []any{args}, nil)
}

func (s *AdeTaskService) SetBranchTemp(ctx context.Context, args adewire.SetBranchTempArgs) error {
	return s.c.Call(ctx, "AdeTaskService.SetBranchTemp", []any{args}, nil)
}

func (s *AdeTaskService) SetFolderHidden(ctx context.Context, args adewire.FolderHiddenArgs) (adewire.Folder, error) {
	var out adewire.Folder
	err := s.c.Call(ctx, "AdeTaskService.SetFolderHidden", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) SetFolderWatch(ctx context.Context, args adewire.FolderArgs) (adewire.Folder, error) {
	var out adewire.Folder
	err := s.c.Call(ctx, "AdeTaskService.SetFolderWatch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) SetPlan(ctx context.Context, args adewire.SetPlanArgs) error {
	return s.c.Call(ctx, "AdeTaskService.SetPlan", []any{args}, nil)
}

func (s *AdeTaskService) SetQueuedAfter(ctx context.Context, args adewire.SetQueuedAfterArgs) error {
	return s.c.Call(ctx, "AdeTaskService.SetQueuedAfter", []any{args}, nil)
}

func (s *AdeTaskService) SetTaskBranch(ctx context.Context, args adewire.SetTaskBranchArgs) (adewire.Branch, error) {
	var out adewire.Branch
	err := s.c.Call(ctx, "AdeTaskService.SetTaskBranch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) ShelveTask(ctx context.Context, args adewire.ShelveTaskArgs) error {
	return s.c.Call(ctx, "AdeTaskService.ShelveTask", []any{args}, nil)
}

func (s *AdeTaskService) StartAdHoc(ctx context.Context, args adewire.StartAdHocArgs) (adewire.Launch, error) {
	var out adewire.Launch
	err := s.c.Call(ctx, "AdeTaskService.StartAdHoc", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) StartBranch(ctx context.Context, args adewire.StartBranchArgs) (adewire.Launch, error) {
	var out adewire.Launch
	err := s.c.Call(ctx, "AdeTaskService.StartBranch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) StartTask(ctx context.Context, args adewire.StartTaskArgs) (adewire.Launch, error) {
	var out adewire.Launch
	err := s.c.Call(ctx, "AdeTaskService.StartTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TakeOver(ctx context.Context, args adewire.TakeOverArgs) (adewire.Launch, error) {
	var out adewire.Launch
	err := s.c.Call(ctx, "AdeTaskService.TakeOver", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFileBlame(ctx context.Context, args bridge.AdeTaskFileBlameArgs) (porcelain.BlameLine, error) {
	var out porcelain.BlameLine
	err := s.c.Call(ctx, "AdeTaskService.TaskFileBlame", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFileGoToTarget(ctx context.Context, args adewire.TaskFileGoToTargetArgs) (gitsession.GoToTarget, error) {
	var out gitsession.GoToTarget
	err := s.c.Call(ctx, "AdeTaskService.TaskFileGoToTarget", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFileOpenInEditor(ctx context.Context, args bridge.AdeTaskFileArgs) error {
	return s.c.Call(ctx, "AdeTaskService.TaskFileOpenInEditor", []any{args}, nil)
}

func (s *AdeTaskService) TaskFileRead(ctx context.Context, args bridge.AdeTaskFileArgs) (codeworkspace.FileContent, error) {
	var out codeworkspace.FileContent
	err := s.c.Call(ctx, "AdeTaskService.TaskFileRead", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFileReveal(ctx context.Context, args bridge.AdeTaskFileArgs) error {
	return s.c.Call(ctx, "AdeTaskService.TaskFileReveal", []any{args}, nil)
}

func (s *AdeTaskService) TaskFileWrite(ctx context.Context, args bridge.AdeTaskFileWriteArgs) (bridge.CodeWorkspaceWriteResult, error) {
	var out bridge.CodeWorkspaceWriteResult
	err := s.c.Call(ctx, "AdeTaskService.TaskFileWrite", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFiles(ctx context.Context, args bridge.AdeTaskFilesDirArgs) (bridge.AdeTaskFileDir, error) {
	var out bridge.AdeTaskFileDir
	err := s.c.Call(ctx, "AdeTaskService.TaskFiles", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFilesCancelSearch(args adewire.BranchArgs) error {
	return s.c.Call(context.Background(), "AdeTaskService.TaskFilesCancelSearch", []any{args}, nil)
}

func (s *AdeTaskService) TaskFilesClose(args adewire.BranchArgs) error {
	return s.c.Call(context.Background(), "AdeTaskService.TaskFilesClose", []any{args}, nil)
}

func (s *AdeTaskService) TaskFilesFind(ctx context.Context, args bridge.AdeTaskFilesFindArgs) (filesearch.FoundPaths, error) {
	var out filesearch.FoundPaths
	err := s.c.Call(ctx, "AdeTaskService.TaskFilesFind", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFilesLaunchers() bridge.AdeTaskLaunchers {
	var out bridge.AdeTaskLaunchers
	if err := s.c.Call(context.Background(), "AdeTaskService.TaskFilesLaunchers", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *AdeTaskService) TaskFilesSearch(ctx context.Context, args bridge.AdeTaskFilesSearchArgs) (bridge.CodeWorkspaceSearchHandle, error) {
	var out bridge.CodeWorkspaceSearchHandle
	err := s.c.Call(ctx, "AdeTaskService.TaskFilesSearch", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskFilesStatus(ctx context.Context, args adewire.BranchArgs) (bridge.AdeTaskFileStatus, error) {
	var out bridge.AdeTaskFileStatus
	err := s.c.Call(ctx, "AdeTaskService.TaskFilesStatus", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskProofs(ctx context.Context, args adewire.TaskArgs) (adewire.TaskProofsResult, error) {
	var out adewire.TaskProofsResult
	err := s.c.Call(ctx, "AdeTaskService.TaskProofs", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) TaskReviewComments(ctx context.Context, args adewire.TaskArgs) (adewire.TaskReviewComments, error) {
	var out adewire.TaskReviewComments
	err := s.c.Call(ctx, "AdeTaskService.TaskReviewComments", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Timeline(ctx context.Context, args adewire.TaskArgs) (adewire.TaskTimeline, error) {
	var out adewire.TaskTimeline
	err := s.c.Call(ctx, "AdeTaskService.Timeline", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) UpdateHandover(ctx context.Context, args adewire.UpdateHandoverArgs) error {
	return s.c.Call(ctx, "AdeTaskService.UpdateHandover", []any{args}, nil)
}

func (s *AdeTaskService) UpdateTask(ctx context.Context, args adewire.UpdateTaskArgs) (adewire.Task, error) {
	var out adewire.Task
	err := s.c.Call(ctx, "AdeTaskService.UpdateTask", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) UpdateTaskRepo(ctx context.Context, args adewire.UpdateTaskRepoArgs) (adewire.Branch, error) {
	var out adewire.Branch
	err := s.c.Call(ctx, "AdeTaskService.UpdateTaskRepo", []any{args}, &out)
	return out, err
}

func (s *AdeTaskService) Workflows(ctx context.Context) (adewire.WorkflowsResult, error) {
	var out adewire.WorkflowsResult
	err := s.c.Call(ctx, "AdeTaskService.Workflows", nil, &out)
	return out, err
}

// AgentContextService is the bound service of that name.
type AgentContextService struct{ c Caller }

func (s *AgentContextService) Get() (agentctx.View, error) {
	var out agentctx.View
	err := s.c.Call(context.Background(), "AgentContextService.Get", nil, &out)
	return out, err
}

func (s *AgentContextService) Save(args agentctx.SaveArgs) (agentctx.View, error) {
	var out agentctx.View
	err := s.c.Call(context.Background(), "AgentContextService.Save", []any{args}, &out)
	return out, err
}

// AgentNotifyService is the bound service of that name.
type AgentNotifyService struct{ c Caller }

func (s *AgentNotifyService) ReportFocus(a bridge.ReportFocusArgs) error {
	return s.c.Call(context.Background(), "AgentNotifyService.ReportFocus", []any{a}, nil)
}

func (s *AgentNotifyService) SendTest() error {
	return s.c.Call(context.Background(), "AgentNotifyService.SendTest", nil, nil)
}

// AgentPortService is the bound service of that name.
type AgentPortService struct{ c Caller }

func (s *AgentPortService) Backups(ctx context.Context, args agentport.BackupsArgs) ([]agentport.Backup, error) {
	var out []agentport.Backup
	err := s.c.Call(ctx, "AgentPortService.Backups", []any{args}, &out)
	return out, err
}

func (s *AgentPortService) Cancel(args agentport.CancelArgs) {
	if err := s.c.Call(context.Background(), "AgentPortService.Cancel", []any{args}, nil); err != nil {
		s.c.Broke(err)
	}
}

func (s *AgentPortService) ExportApply(ctx context.Context, args agentport.ExportApplyArgs) (agentport.PortResult, error) {
	var out agentport.PortResult
	err := s.c.Call(ctx, "AgentPortService.ExportApply", []any{args}, &out)
	return out, err
}

func (s *AgentPortService) ExportPreview(ctx context.Context, args agentport.ExportPreviewArgs) (agentport.ExportPreview, error) {
	var out agentport.ExportPreview
	err := s.c.Call(ctx, "AgentPortService.ExportPreview", []any{args}, &out)
	return out, err
}

func (s *AgentPortService) ImportApply(ctx context.Context, args agentport.ImportApplyArgs) (agentport.PortResult, error) {
	var out agentport.PortResult
	err := s.c.Call(ctx, "AgentPortService.ImportApply", []any{args}, &out)
	return out, err
}

func (s *AgentPortService) ImportPreview(ctx context.Context, args agentport.ImportPreviewArgs) (agentport.ImportPreview, error) {
	var out agentport.ImportPreview
	err := s.c.Call(ctx, "AgentPortService.ImportPreview", []any{args}, &out)
	return out, err
}

func (s *AgentPortService) List(ctx context.Context) []agentport.PortProvider {
	var out []agentport.PortProvider
	if err := s.c.Call(ctx, "AgentPortService.List", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *AgentPortService) Restore(ctx context.Context, args agentport.RestoreArgs) (agentport.PortResult, error) {
	var out agentport.PortResult
	err := s.c.Call(ctx, "AgentPortService.Restore", []any{args}, &out)
	return out, err
}

// AgentService is the bound service of that name.
type AgentService struct{ c Caller }

func (s *AgentService) Info() (agentsvc.Info, error) {
	var out agentsvc.Info
	err := s.c.Call(context.Background(), "AgentService.Info", nil, &out)
	return out, err
}

func (s *AgentService) InfoFor(id string) (agentsvc.Info, error) {
	var out agentsvc.Info
	err := s.c.Call(context.Background(), "AgentService.InfoFor", []any{id}, &out)
	return out, err
}

func (s *AgentService) List() ([]agentsvc.Entry, error) {
	var out []agentsvc.Entry
	err := s.c.Call(context.Background(), "AgentService.List", nil, &out)
	return out, err
}

// AgentSettingsService is the bound service of that name.
type AgentSettingsService struct{ c Caller }

func (s *AgentSettingsService) DeleteSecret(args agentcfg.DeleteSecretArgs) (agentcfg.View, error) {
	var out agentcfg.View
	err := s.c.Call(context.Background(), "AgentSettingsService.DeleteSecret", []any{args}, &out)
	return out, err
}

func (s *AgentSettingsService) Get() (agentcfg.View, error) {
	var out agentcfg.View
	err := s.c.Call(context.Background(), "AgentSettingsService.Get", nil, &out)
	return out, err
}

func (s *AgentSettingsService) Save(args agentcfg.SaveArgs) (agentcfg.View, error) {
	var out agentcfg.View
	err := s.c.Call(context.Background(), "AgentSettingsService.Save", []any{args}, &out)
	return out, err
}

func (s *AgentSettingsService) SetSecret(args agentcfg.SetSecretArgs) (agentcfg.View, error) {
	var out agentcfg.View
	err := s.c.Call(context.Background(), "AgentSettingsService.SetSecret", []any{args}, &out)
	return out, err
}

// AgentUsageService is the bound service of that name.
type AgentUsageService struct{ c Caller }

func (s *AgentUsageService) Get() (agentusage.Snapshot, error) {
	var out agentusage.Snapshot
	err := s.c.Call(context.Background(), "AgentUsageService.Get", nil, &out)
	return out, err
}

// AppService is the bound service of that name.
type AppService struct{ c Caller }

func (s *AppService) Info() (bridge.AppInfo, error) {
	var out bridge.AppInfo
	err := s.c.Call(context.Background(), "AppService.Info", nil, &out)
	return out, err
}

// ApprovalsService is the bound service of that name.
type ApprovalsService struct{ c Caller }

func (s *ApprovalsService) Answer(args approvals.AnswerArgs) ([]approvals.Result, error) {
	var out []approvals.Result
	err := s.c.Call(context.Background(), "ApprovalsService.Answer", []any{args}, &out)
	return out, err
}

func (s *ApprovalsService) List() ([]approvals.Item, error) {
	var out []approvals.Item
	err := s.c.Call(context.Background(), "ApprovalsService.List", nil, &out)
	return out, err
}

// CaptureService is the bound service of that name.
type CaptureService struct{ c Caller }

func (s *CaptureService) Confirm(ctx context.Context, args bridge.CaptureConfirmArgs) (bridge.CaptureResult, error) {
	var out bridge.CaptureResult
	err := s.c.Call(ctx, "CaptureService.Confirm", []any{args}, &out)
	return out, err
}

func (s *CaptureService) Dismiss(ctx context.Context, args bridge.CaptureWindowArgs) error {
	return s.c.Call(ctx, "CaptureService.Dismiss", []any{args}, nil)
}

func (s *CaptureService) Ready(ctx context.Context, args bridge.CaptureWindowArgs) error {
	return s.c.Call(ctx, "CaptureService.Ready", []any{args}, nil)
}

func (s *CaptureService) Status(ctx context.Context) (shell.HotkeyState, error) {
	var out shell.HotkeyState
	err := s.c.Call(ctx, "CaptureService.Status", nil, &out)
	return out, err
}

func (s *CaptureService) WindowItem(ctx context.Context, args bridge.CaptureWindowArgs) (*bridge.CaptureItem, error) {
	var out *bridge.CaptureItem
	err := s.c.Call(ctx, "CaptureService.WindowItem", []any{args}, &out)
	return out, err
}

// CodeWorkspaceService is the bound service of that name.
type CodeWorkspaceService struct{ c Caller }

func (s *CodeWorkspaceService) CloseWorkspace(args bridge.CodeWorkspaceIDArgs) error {
	return s.c.Call(context.Background(), "CodeWorkspaceService.CloseWorkspace", []any{args}, nil)
}

func (s *CodeWorkspaceService) ImportRepo(ctx context.Context, args bridge.CodeWorkspaceImportArgs) (model.CodeRepo, error) {
	var out model.CodeRepo
	err := s.c.Call(ctx, "CodeWorkspaceService.ImportRepo", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) ListRepos() ([]model.CodeRepo, error) {
	var out []model.CodeRepo
	err := s.c.Call(context.Background(), "CodeWorkspaceService.ListRepos", nil, &out)
	return out, err
}

func (s *CodeWorkspaceService) OpenWorkspace(ctx context.Context, args bridge.CodeWorkspaceIDArgs) error {
	return s.c.Call(ctx, "CodeWorkspaceService.OpenWorkspace", []any{args}, nil)
}

func (s *CodeWorkspaceService) ReadDiff(ctx context.Context, args bridge.CodeWorkspaceReadFileArgs) (codeworkspace.DiffContent, error) {
	var out codeworkspace.DiffContent
	err := s.c.Call(ctx, "CodeWorkspaceService.ReadDiff", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) ReadFile(ctx context.Context, args bridge.CodeWorkspaceReadFileArgs) (codeworkspace.FileContent, error) {
	var out codeworkspace.FileContent
	err := s.c.Call(ctx, "CodeWorkspaceService.ReadFile", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) ReadFileForEdit(ctx context.Context, args bridge.CodeWorkspaceReadFileArgs) (codeworkspace.EditContent, error) {
	var out codeworkspace.EditContent
	err := s.c.Call(ctx, "CodeWorkspaceService.ReadFileForEdit", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) RemoveRepo(args bridge.CodeWorkspaceIDArgs) error {
	return s.c.Call(context.Background(), "CodeWorkspaceService.RemoveRepo", []any{args}, nil)
}

func (s *CodeWorkspaceService) RenameRepo(args bridge.CodeWorkspaceRenameArgs) (model.CodeRepo, error) {
	var out model.CodeRepo
	err := s.c.Call(context.Background(), "CodeWorkspaceService.RenameRepo", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) ReorderRepos(args bridge.CodeWorkspaceReorderArgs) ([]model.CodeRepo, error) {
	var out []model.CodeRepo
	err := s.c.Call(context.Background(), "CodeWorkspaceService.ReorderRepos", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) RepoHeads(ctx context.Context, args bridge.CodeRepoHeadsArgs) ([]bridge.CodeRepoHead, error) {
	var out []bridge.CodeRepoHead
	err := s.c.Call(ctx, "CodeWorkspaceService.RepoHeads", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) RepoWorktreeLinks(ctx context.Context) ([]bridge.CodeRepoWorktreeLink, error) {
	var out []bridge.CodeRepoWorktreeLink
	err := s.c.Call(ctx, "CodeWorkspaceService.RepoWorktreeLinks", nil, &out)
	return out, err
}

func (s *CodeWorkspaceService) SetRepoColor(args bridge.CodeWorkspaceSetColorArgs) (model.CodeRepo, error) {
	var out model.CodeRepo
	err := s.c.Call(context.Background(), "CodeWorkspaceService.SetRepoColor", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) SetRepoHidden(args bridge.CodeWorkspaceSetHiddenArgs) (model.CodeRepo, error) {
	var out model.CodeRepo
	err := s.c.Call(context.Background(), "CodeWorkspaceService.SetRepoHidden", []any{args}, &out)
	return out, err
}

func (s *CodeWorkspaceService) Shutdown() {
	if err := s.c.Call(context.Background(), "CodeWorkspaceService.Shutdown", nil, nil); err != nil {
		s.c.Broke(err)
	}
}

func (s *CodeWorkspaceService) WriteFile(ctx context.Context, args bridge.CodeWorkspaceWriteFileArgs) (bridge.CodeWorkspaceWriteResult, error) {
	var out bridge.CodeWorkspaceWriteResult
	err := s.c.Call(ctx, "CodeWorkspaceService.WriteFile", []any{args}, &out)
	return out, err
}

// ConfigSyncService is the bound service of that name.
type ConfigSyncService struct{ c Caller }

func (s *ConfigSyncService) Apply(args bridge.ConfigSyncApplyArgs) (configsync.ApplyResult, error) {
	var out configsync.ApplyResult
	err := s.c.Call(context.Background(), "ConfigSyncService.Apply", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) CloseReview() error {
	return s.c.Call(context.Background(), "ConfigSyncService.CloseReview", nil, nil)
}

func (s *ConfigSyncService) Dismiss(args bridge.ConfigSyncDismissArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.Dismiss", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) FetchNow(args bridge.ConfigSyncFetchArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.FetchNow", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) IsReviewWindow(args bridge.ConfigSyncWindowArgs) (bool, error) {
	var out bool
	err := s.c.Call(context.Background(), "ConfigSyncService.IsReviewWindow", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) OpenReview() error {
	return s.c.Call(context.Background(), "ConfigSyncService.OpenReview", nil, nil)
}

func (s *ConfigSyncService) Preview() (configsync.Preview, error) {
	var out configsync.Preview
	err := s.c.Call(context.Background(), "ConfigSyncService.Preview", nil, &out)
	return out, err
}

func (s *ConfigSyncService) RemoveRepo() (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.RemoveRepo", nil, &out)
	return out, err
}

func (s *ConfigSyncService) RepoSharedText(args bridge.ConfigSyncRepoArgs) (string, error) {
	var out string
	err := s.c.Call(context.Background(), "ConfigSyncService.RepoSharedText", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) SetDeactivated(args bridge.ConfigSyncDeactivateArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.SetDeactivated", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) SetFetchMinutes(args bridge.ConfigSyncMinutesArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.SetFetchMinutes", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) SetMode(args bridge.ConfigSyncModeArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.SetMode", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) SetRepo(args bridge.ConfigSyncSetRepoArgs) (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.SetRepo", []any{args}, &out)
	return out, err
}

func (s *ConfigSyncService) Status() (configsync.Status, error) {
	var out configsync.Status
	err := s.c.Call(context.Background(), "ConfigSyncService.Status", nil, &out)
	return out, err
}

// CustomScriptsService is the bound service of that name.
type CustomScriptsService struct{ c Caller }

func (s *CustomScriptsService) Create(args scripts.CreateArgs) (scripts.CustomScript, error) {
	var out scripts.CustomScript
	err := s.c.Call(context.Background(), "CustomScriptsService.Create", []any{args}, &out)
	return out, err
}

func (s *CustomScriptsService) Delete(args scripts.DeleteArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.Delete", []any{args}, nil)
}

func (s *CustomScriptsService) DeleteCollection(args scripts.DeleteCollectionArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.DeleteCollection", []any{args}, nil)
}

func (s *CustomScriptsService) File(args scripts.FileArgs) (scripts.FileView, error) {
	var out scripts.FileView
	err := s.c.Call(context.Background(), "CustomScriptsService.File", []any{args}, &out)
	return out, err
}

func (s *CustomScriptsService) Form(args scripts.FormArgs) (configfs.FormResult, error) {
	var out configfs.FormResult
	err := s.c.Call(context.Background(), "CustomScriptsService.Form", []any{args}, &out)
	return out, err
}

func (s *CustomScriptsService) List() (scripts.Snapshot, error) {
	var out scripts.Snapshot
	err := s.c.Call(context.Background(), "CustomScriptsService.List", nil, &out)
	return out, err
}

func (s *CustomScriptsService) Move(args scripts.MoveArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.Move", []any{args}, nil)
}

func (s *CustomScriptsService) RenameCollection(args scripts.RenameCollectionArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.RenameCollection", []any{args}, nil)
}

func (s *CustomScriptsService) Reorder(args scripts.ReorderArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.Reorder", []any{args}, nil)
}

func (s *CustomScriptsService) ReorderCollections(args scripts.ReorderCollectionsArgs) error {
	return s.c.Call(context.Background(), "CustomScriptsService.ReorderCollections", []any{args}, nil)
}

func (s *CustomScriptsService) SaveFile(args scripts.SaveFileArgs) (scripts.FileView, error) {
	var out scripts.FileView
	err := s.c.Call(context.Background(), "CustomScriptsService.SaveFile", []any{args}, &out)
	return out, err
}

func (s *CustomScriptsService) SetScheduleTarget(args scripts.SetScheduleTargetArgs) (scripts.CustomScript, error) {
	var out scripts.CustomScript
	err := s.c.Call(context.Background(), "CustomScriptsService.SetScheduleTarget", []any{args}, &out)
	return out, err
}

func (s *CustomScriptsService) SetSecrets(args scripts.SetSecretsArgs) (scripts.CustomScript, error) {
	var out scripts.CustomScript
	err := s.c.Call(context.Background(), "CustomScriptsService.SetSecrets", []any{args}, &out)
	return out, err
}

// DockerService is the bound service of that name.
type DockerService struct{ c Caller }

func (s *DockerService) ContainerEditSpec(args docker.IDArgs) (docker.EditSpec, error) {
	var out docker.EditSpec
	err := s.c.Call(context.Background(), "DockerService.ContainerEditSpec", []any{args}, &out)
	return out, err
}

func (s *DockerService) ContainerSize(args docker.IDArgs) (docker.ContainerSize, error) {
	var out docker.ContainerSize
	err := s.c.Call(context.Background(), "DockerService.ContainerSize", []any{args}, &out)
	return out, err
}

func (s *DockerService) Containers(args docker.ListArgs) ([]docker.Container, error) {
	var out []docker.Container
	err := s.c.Call(context.Background(), "DockerService.Containers", []any{args}, &out)
	return out, err
}

func (s *DockerService) Contexts() ([]docker.ContextInfo, error) {
	var out []docker.ContextInfo
	err := s.c.Call(context.Background(), "DockerService.Contexts", nil, &out)
	return out, err
}

func (s *DockerService) DiskUsage() (docker.DiskUsage, error) {
	var out docker.DiskUsage
	err := s.c.Call(context.Background(), "DockerService.DiskUsage", nil, &out)
	return out, err
}

func (s *DockerService) ExecClose(args docker.ExecCloseArgs) error {
	return s.c.Call(context.Background(), "DockerService.ExecClose", []any{args}, nil)
}

func (s *DockerService) ExecOpen(args docker.ExecOpenArgs) (docker.ExecOpenResult, error) {
	var out docker.ExecOpenResult
	err := s.c.Call(context.Background(), "DockerService.ExecOpen", []any{args}, &out)
	return out, err
}

func (s *DockerService) ExecResize(args docker.ExecResizeArgs) error {
	return s.c.Call(context.Background(), "DockerService.ExecResize", []any{args}, nil)
}

func (s *DockerService) ExecWrite(args docker.ExecWriteArgs) error {
	return s.c.Call(context.Background(), "DockerService.ExecWrite", []any{args}, nil)
}

func (s *DockerService) Images() ([]docker.Image, error) {
	var out []docker.Image
	err := s.c.Call(context.Background(), "DockerService.Images", nil, &out)
	return out, err
}

func (s *DockerService) Inspect(args docker.InspectArgs) (docker.InspectResult, error) {
	var out docker.InspectResult
	err := s.c.Call(context.Background(), "DockerService.Inspect", []any{args}, &out)
	return out, err
}

func (s *DockerService) InspectContainer(args docker.IDArgs) (docker.ContainerDetail, error) {
	var out docker.ContainerDetail
	err := s.c.Call(context.Background(), "DockerService.InspectContainer", []any{args}, &out)
	return out, err
}

func (s *DockerService) LogsClose(args docker.StreamArgs) error {
	return s.c.Call(context.Background(), "DockerService.LogsClose", []any{args}, nil)
}

func (s *DockerService) LogsOpen(args docker.LogsOpenArgs) error {
	return s.c.Call(context.Background(), "DockerService.LogsOpen", []any{args}, nil)
}

func (s *DockerService) Networks() ([]docker.Network, error) {
	var out []docker.Network
	err := s.c.Call(context.Background(), "DockerService.Networks", nil, &out)
	return out, err
}

func (s *DockerService) RecreateContainer(args docker.RecreateArgs) (docker.RecreateResult, error) {
	var out docker.RecreateResult
	err := s.c.Call(context.Background(), "DockerService.RecreateContainer", []any{args}, &out)
	return out, err
}

func (s *DockerService) Restart(args docker.IDArgs) error {
	return s.c.Call(context.Background(), "DockerService.Restart", []any{args}, nil)
}

func (s *DockerService) RestoreContainers(args docker.RestoreArgs) (docker.RestoreResult, error) {
	var out docker.RestoreResult
	err := s.c.Call(context.Background(), "DockerService.RestoreContainers", []any{args}, &out)
	return out, err
}

func (s *DockerService) RestoreDismiss(args docker.RestoreDismissArgs) error {
	return s.c.Call(context.Background(), "DockerService.RestoreDismiss", []any{args}, nil)
}

func (s *DockerService) RestoreState() (docker.RestoreState, error) {
	var out docker.RestoreState
	err := s.c.Call(context.Background(), "DockerService.RestoreState", nil, &out)
	return out, err
}

func (s *DockerService) Start(args docker.IDArgs) error {
	return s.c.Call(context.Background(), "DockerService.Start", []any{args}, nil)
}

func (s *DockerService) StatsSubscribe(args docker.StatsArgs) error {
	return s.c.Call(context.Background(), "DockerService.StatsSubscribe", []any{args}, nil)
}

func (s *DockerService) StatsUnsubscribe(args docker.WindowArgs) error {
	return s.c.Call(context.Background(), "DockerService.StatsUnsubscribe", []any{args}, nil)
}

func (s *DockerService) Status(args docker.StatusArgs) (docker.Status, error) {
	var out docker.Status
	err := s.c.Call(context.Background(), "DockerService.Status", []any{args}, &out)
	return out, err
}

func (s *DockerService) Stop(args docker.IDArgs) error {
	return s.c.Call(context.Background(), "DockerService.Stop", []any{args}, nil)
}

func (s *DockerService) Unwatch(args docker.WindowArgs) error {
	return s.c.Call(context.Background(), "DockerService.Unwatch", []any{args}, nil)
}

func (s *DockerService) UpdateContainer(args docker.UpdateArgs) (docker.UpdateResult, error) {
	var out docker.UpdateResult
	err := s.c.Call(context.Background(), "DockerService.UpdateContainer", []any{args}, &out)
	return out, err
}

func (s *DockerService) UseContext(args docker.UseContextArgs) (docker.Status, error) {
	var out docker.Status
	err := s.c.Call(context.Background(), "DockerService.UseContext", []any{args}, &out)
	return out, err
}

func (s *DockerService) Volumes() ([]docker.Volume, error) {
	var out []docker.Volume
	err := s.c.Call(context.Background(), "DockerService.Volumes", nil, &out)
	return out, err
}

func (s *DockerService) Watch(args docker.WindowArgs) error {
	return s.c.Call(context.Background(), "DockerService.Watch", []any{args}, nil)
}

// FileHandlersService is the bound service of that name.
type FileHandlersService struct{ c Caller }

func (s *FileHandlersService) Set(args filehandlers.SetArgs) (filehandlers.SetResult, error) {
	var out filehandlers.SetResult
	err := s.c.Call(context.Background(), "FileHandlersService.Set", []any{args}, &out)
	return out, err
}

func (s *FileHandlersService) Status() (filehandlers.StatusResult, error) {
	var out filehandlers.StatusResult
	err := s.c.Call(context.Background(), "FileHandlersService.Status", nil, &out)
	return out, err
}

// FilesService is the bound service of that name.
type FilesService struct{ c Caller }

func (s *FilesService) ChooseFolder(args bridge.FilesChooseFolderArgs) (bridge.FilesChooseFolderResult, error) {
	var out bridge.FilesChooseFolderResult
	err := s.c.Call(context.Background(), "FilesService.ChooseFolder", []any{args}, &out)
	return out, err
}

func (s *FilesService) ChooseOpen(args bridge.FilesChooseOpenArgs) (bridge.FilesChooseOpenResult, error) {
	var out bridge.FilesChooseOpenResult
	err := s.c.Call(context.Background(), "FilesService.ChooseOpen", []any{args}, &out)
	return out, err
}

func (s *FilesService) ChooseOpenMany(args bridge.FilesChooseOpenArgs) (bridge.FilesChooseOpenManyResult, error) {
	var out bridge.FilesChooseOpenManyResult
	err := s.c.Call(context.Background(), "FilesService.ChooseOpenMany", []any{args}, &out)
	return out, err
}

func (s *FilesService) ChooseSave(args bridge.FilesChooseSaveArgs) (bridge.FilesChooseSaveResult, error) {
	var out bridge.FilesChooseSaveResult
	err := s.c.Call(context.Background(), "FilesService.ChooseSave", []any{args}, &out)
	return out, err
}

// GitCredentialService is the bound service of that name.
type GitCredentialService struct{ c Caller }

func (s *GitCredentialService) Pending() []bridge.GitCredentialPrompt {
	var out []bridge.GitCredentialPrompt
	if err := s.c.Call(context.Background(), "GitCredentialService.Pending", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *GitCredentialService) Provide(args bridge.GitCredentialProvideArgs) (bool, error) {
	var out bool
	err := s.c.Call(context.Background(), "GitCredentialService.Provide", []any{args}, &out)
	return out, err
}

// GitHostService is the bound service of that name.
type GitHostService struct{ c Caller }

func (s *GitHostService) OpenChangeRequestURL(args bridge.OpenChangeRequestURLArgs) error {
	return s.c.Call(context.Background(), "GitHostService.OpenChangeRequestURL", []any{args}, nil)
}

func (s *GitHostService) Providers() githost.Providers {
	var out githost.Providers
	if err := s.c.Call(context.Background(), "GitHostService.Providers", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *GitHostService) Tools(ctx context.Context, args bridge.ToolsArgs) (bridge.ToolsResult, error) {
	var out bridge.ToolsResult
	err := s.c.Call(ctx, "GitHostService.Tools", []any{args}, &out)
	return out, err
}

// GitService is the bound service of that name.
type GitService struct{ c Caller }

func (s *GitService) AppInit(ctx context.Context, a bridge.GitAppInitArgs) (gitrpc.AppInitResult, error) {
	var out gitrpc.AppInitResult
	err := s.c.Call(ctx, "GitService.AppInit", []any{a}, &out)
	return out, err
}

func (s *GitService) BlameLine(ctx context.Context, a bridge.GitBlameLineArgs) (porcelain.BlameLine, error) {
	var out porcelain.BlameLine
	err := s.c.Call(ctx, "GitService.BlameLine", []any{a}, &out)
	return out, err
}

func (s *GitService) BranchChangeRequestIndex(ctx context.Context, a bridge.GitBranchChangeRequestIndexArgs) (gitrpc.BranchChangeRequestIndexResult, error) {
	var out gitrpc.BranchChangeRequestIndexResult
	err := s.c.Call(ctx, "GitService.BranchChangeRequestIndex", []any{a}, &out)
	return out, err
}

func (s *GitService) BranchResolveChangeRequest(ctx context.Context, a bridge.GitBranchResolveChangeRequestArgs) (gitrpc.ChangeRequestLookup, error) {
	var out gitrpc.ChangeRequestLookup
	err := s.c.Call(ctx, "GitService.BranchResolveChangeRequest", []any{a}, &out)
	return out, err
}

func (s *GitService) BranchSyncChangeRequests(ctx context.Context, a bridge.GitBranchSyncChangeRequestsArgs) (struct {
}, error) {
	var out struct {
	}
	err := s.c.Call(ctx, "GitService.BranchSyncChangeRequests", []any{a}, &out)
	return out, err
}

func (s *GitService) ChangeRequestBrowserUrl(ctx context.Context, a bridge.GitChangeRequestBrowserUrlArgs) (gitrpc.ChangeRequestBrowserUrlResult, error) {
	var out gitrpc.ChangeRequestBrowserUrlResult
	err := s.c.Call(ctx, "GitService.ChangeRequestBrowserUrl", []any{a}, &out)
	return out, err
}

func (s *GitService) ChangeRequestComment(ctx context.Context, a bridge.GitChangeRequestCommentArgs) (gitrpc.ChangeRequestPostResult, error) {
	var out gitrpc.ChangeRequestPostResult
	err := s.c.Call(ctx, "GitService.ChangeRequestComment", []any{a}, &out)
	return out, err
}

func (s *GitService) ChangeRequestLineComment(ctx context.Context, a bridge.GitChangeRequestLineCommentArgs) (gitrpc.ChangeRequestLineCommentResult, error) {
	var out gitrpc.ChangeRequestLineCommentResult
	err := s.c.Call(ctx, "GitService.ChangeRequestLineComment", []any{a}, &out)
	return out, err
}

func (s *GitService) ChangeRequestReviewState(ctx context.Context, a bridge.GitChangeRequestReviewStateArgs) (gitrpc.ChangeRequestReviewStateResult, error) {
	var out gitrpc.ChangeRequestReviewStateResult
	err := s.c.Call(ctx, "GitService.ChangeRequestReviewState", []any{a}, &out)
	return out, err
}

func (s *GitService) ChangeRequestSubmitReview(ctx context.Context, a bridge.GitChangeRequestSubmitReviewArgs) (gitrpc.ChangeRequestPostResult, error) {
	var out gitrpc.ChangeRequestPostResult
	err := s.c.Call(ctx, "GitService.ChangeRequestSubmitReview", []any{a}, &out)
	return out, err
}

func (s *GitService) CommitDetail(ctx context.Context, a bridge.GitCommitDetailArgs) (porcelain.CommitDetail, error) {
	var out porcelain.CommitDetail
	err := s.c.Call(ctx, "GitService.CommitDetail", []any{a}, &out)
	return out, err
}

func (s *GitService) CommitFileDiff(ctx context.Context, a bridge.GitCommitFileDiffArgs) (gitsession.FileDiffResult, error) {
	var out gitsession.FileDiffResult
	err := s.c.Call(ctx, "GitService.CommitFileDiff", []any{a}, &out)
	return out, err
}

func (s *GitService) CommitResolveChangeRequests(ctx context.Context, a bridge.GitCommitResolveChangeRequestsArgs) (gitrpc.ChangeRequestLookup, error) {
	var out gitrpc.ChangeRequestLookup
	err := s.c.Call(ctx, "GitService.CommitResolveChangeRequests", []any{a}, &out)
	return out, err
}

func (s *GitService) FileGoToTarget(ctx context.Context, a bridge.GitFileGoToTargetArgs) (gitsession.GoToTarget, error) {
	var out gitsession.GoToTarget
	err := s.c.Call(ctx, "GitService.FileGoToTarget", []any{a}, &out)
	return out, err
}

func (s *GitService) FileRead(ctx context.Context, a bridge.GitFileReadArgs) (gitsession.BlobResult, error) {
	var out gitsession.BlobResult
	err := s.c.Call(ctx, "GitService.FileRead", []any{a}, &out)
	return out, err
}

func (s *GitService) GitHostInfo(ctx context.Context, a bridge.GitGitHostInfoArgs) (gitrpc.GitHostInfoResult, error) {
	var out gitrpc.GitHostInfoResult
	err := s.c.Call(ctx, "GitService.GitHostInfo", []any{a}, &out)
	return out, err
}

func (s *GitService) GraphLoadMore(ctx context.Context, a bridge.GitGraphLoadMoreArgs) (gitrpc.GraphLoadMoreResult, error) {
	var out gitrpc.GraphLoadMoreResult
	err := s.c.Call(ctx, "GitService.GraphLoadMore", []any{a}, &out)
	return out, err
}

func (s *GitService) GraphRefresh(ctx context.Context, a bridge.GitGraphRefreshArgs) (gitrpc.GraphRefreshResult, error) {
	var out gitrpc.GraphRefreshResult
	err := s.c.Call(ctx, "GitService.GraphRefresh", []any{a}, &out)
	return out, err
}

func (s *GitService) GraphReportFailure(ctx context.Context, a bridge.GitGraphReportFailureArgs) (struct {
}, error) {
	var out struct {
	}
	err := s.c.Call(ctx, "GitService.GraphReportFailure", []any{a}, &out)
	return out, err
}

func (s *GitService) GraphStatus(ctx context.Context, a bridge.GitGraphStatusArgs) (gitrpc.GraphStatusResult, error) {
	var out gitrpc.GraphStatusResult
	err := s.c.Call(ctx, "GitService.GraphStatus", []any{a}, &out)
	return out, err
}

func (s *GitService) OpRun(ctx context.Context, a bridge.GitOpRunArgs) (gitsession.OpResult, error) {
	var out gitsession.OpResult
	err := s.c.Call(ctx, "GitService.OpRun", []any{a}, &out)
	return out, err
}

func (s *GitService) PreflightCheckout(ctx context.Context, a bridge.GitPreflightCheckoutArgs) (gitpreflight.CheckoutPreflight, error) {
	var out gitpreflight.CheckoutPreflight
	err := s.c.Call(ctx, "GitService.PreflightCheckout", []any{a}, &out)
	return out, err
}

func (s *GitService) PreflightStashBranch(ctx context.Context, a bridge.GitPreflightStashBranchArgs) (gitpreflight.StashBranchPreflight, error) {
	var out gitpreflight.StashBranchPreflight
	err := s.c.Call(ctx, "GitService.PreflightStashBranch", []any{a}, &out)
	return out, err
}

func (s *GitService) PreflightWorktreeAdd(ctx context.Context, a bridge.GitPreflightWorktreeAddArgs) (gitpreflight.WorktreeAddPreflight, error) {
	var out gitpreflight.WorktreeAddPreflight
	err := s.c.Call(ctx, "GitService.PreflightWorktreeAdd", []any{a}, &out)
	return out, err
}

func (s *GitService) PreflightWorktreeRemove(ctx context.Context, a bridge.GitPreflightWorktreeRemoveArgs) (gitpreflight.WorktreeRemovePreflight, error) {
	var out gitpreflight.WorktreeRemovePreflight
	err := s.c.Call(ctx, "GitService.PreflightWorktreeRemove", []any{a}, &out)
	return out, err
}

func (s *GitService) RefsList(ctx context.Context, a bridge.GitRefsListArgs) (gitsession.RefsResult, error) {
	var out gitsession.RefsResult
	err := s.c.Call(ctx, "GitService.RefsList", []any{a}, &out)
	return out, err
}

func (s *GitService) RemoteCancel(ctx context.Context, a bridge.GitRemoteCancelArgs) (gitrpc.RemoteCancelResult, error) {
	var out gitrpc.RemoteCancelResult
	err := s.c.Call(ctx, "GitService.RemoteCancel", []any{a}, &out)
	return out, err
}

func (s *GitService) RemotePullPreflight(ctx context.Context, a bridge.GitRemotePullPreflightArgs) (gitpreflight.PullPreflight, error) {
	var out gitpreflight.PullPreflight
	err := s.c.Call(ctx, "GitService.RemotePullPreflight", []any{a}, &out)
	return out, err
}

func (s *GitService) RemotePushPreflight(ctx context.Context, a bridge.GitRemotePushPreflightArgs) (gitpreflight.PushPreflight, error) {
	var out gitpreflight.PushPreflight
	err := s.c.Call(ctx, "GitService.RemotePushPreflight", []any{a}, &out)
	return out, err
}

func (s *GitService) RemoteRun(ctx context.Context, a bridge.GitRemoteRunArgs) (gitsession.RemoteOpResult, error) {
	var out gitsession.RemoteOpResult
	err := s.c.Call(ctx, "GitService.RemoteRun", []any{a}, &out)
	return out, err
}

func (s *GitService) RepoClose(ctx context.Context, a bridge.GitRepoCloseArgs) (struct {
}, error) {
	var out struct {
	}
	err := s.c.Call(ctx, "GitService.RepoClose", []any{a}, &out)
	return out, err
}

func (s *GitService) RepoOpen(ctx context.Context, a bridge.GitRepoOpenArgs) (gitrpc.RepoOpenResult, error) {
	var out gitrpc.RepoOpenResult
	err := s.c.Call(ctx, "GitService.RepoOpen", []any{a}, &out)
	return out, err
}

func (s *GitService) RepoSettingsGet(ctx context.Context, a bridge.GitRepoSettingsGetArgs) (gitrpc.RepoSettingsSnapshot, error) {
	var out gitrpc.RepoSettingsSnapshot
	err := s.c.Call(ctx, "GitService.RepoSettingsGet", []any{a}, &out)
	return out, err
}

func (s *GitService) RepoSettingsSet(ctx context.Context, a bridge.GitRepoSettingsSetArgs) (gitrpc.RepoSettingsSnapshot, error) {
	var out gitrpc.RepoSettingsSnapshot
	err := s.c.Call(ctx, "GitService.RepoSettingsSet", []any{a}, &out)
	return out, err
}

func (s *GitService) ResetWindow(ctx context.Context, a bridge.GitResetWindowArgs) (struct {
}, error) {
	var out struct {
	}
	err := s.c.Call(ctx, "GitService.ResetWindow", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentAdd(ctx context.Context, a bridge.GitReviewCommentAddArgs) (gitrpc.ReviewCommentAddResult, error) {
	var out gitrpc.ReviewCommentAddResult
	err := s.c.Call(ctx, "GitService.ReviewCommentAdd", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentClear(ctx context.Context, a bridge.GitReviewCommentClearArgs) (gitrpc.ReviewCommentClearResult, error) {
	var out gitrpc.ReviewCommentClearResult
	err := s.c.Call(ctx, "GitService.ReviewCommentClear", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentEdit(ctx context.Context, a bridge.GitReviewCommentEditArgs) (gitrpc.ReviewCommentEditResult, error) {
	var out gitrpc.ReviewCommentEditResult
	err := s.c.Call(ctx, "GitService.ReviewCommentEdit", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentExport(ctx context.Context, a bridge.GitReviewCommentExportArgs) (gitrpc.ReviewCommentExportResult, error) {
	var out gitrpc.ReviewCommentExportResult
	err := s.c.Call(ctx, "GitService.ReviewCommentExport", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentList(ctx context.Context, a bridge.GitReviewCommentListArgs) (gitsession.CommentListResult, error) {
	var out gitsession.CommentListResult
	err := s.c.Call(ctx, "GitService.ReviewCommentList", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentRemove(ctx context.Context, a bridge.GitReviewCommentRemoveArgs) (gitrpc.ReviewCommentRemoveResult, error) {
	var out gitrpc.ReviewCommentRemoveResult
	err := s.c.Call(ctx, "GitService.ReviewCommentRemove", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentReply(ctx context.Context, a bridge.GitReviewCommentReplyArgs) (gitrpc.ReviewCommentReplyResult, error) {
	var out gitrpc.ReviewCommentReplyResult
	err := s.c.Call(ctx, "GitService.ReviewCommentReply", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewCommentSetState(ctx context.Context, a bridge.GitReviewCommentSetStateArgs) (gitrpc.ReviewCommentSetStateResult, error) {
	var out gitrpc.ReviewCommentSetStateResult
	err := s.c.Call(ctx, "GitService.ReviewCommentSetState", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewFileDiff(ctx context.Context, a bridge.GitReviewFileDiffArgs) (gitsession.ReviewFileDiffResult, error) {
	var out gitsession.ReviewFileDiffResult
	err := s.c.Call(ctx, "GitService.ReviewFileDiff", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewFiles(ctx context.Context, a bridge.GitReviewFilesArgs) (gitsession.RangeFilesResult, error) {
	var out gitsession.RangeFilesResult
	err := s.c.Call(ctx, "GitService.ReviewFiles", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewMark(ctx context.Context, a bridge.GitReviewMarkArgs) (gitrpc.ReviewMarkResult, error) {
	var out gitrpc.ReviewMarkResult
	err := s.c.Call(ctx, "GitService.ReviewMark", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewMarkMany(ctx context.Context, a bridge.GitReviewMarkManyArgs) (gitrpc.ReviewMarkManyResult, error) {
	var out gitrpc.ReviewMarkManyResult
	err := s.c.Call(ctx, "GitService.ReviewMarkMany", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewRemovedDismiss(ctx context.Context, a bridge.GitReviewRemovedDismissArgs) (gitrpc.ReviewRemovedDismissResult, error) {
	var out gitrpc.ReviewRemovedDismissResult
	err := s.c.Call(ctx, "GitService.ReviewRemovedDismiss", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewRemovedList(ctx context.Context, a bridge.GitReviewRemovedListArgs) (gitsession.ReviewRemovedResult, error) {
	var out gitsession.ReviewRemovedResult
	err := s.c.Call(ctx, "GitService.ReviewRemovedList", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewResolveBase(ctx context.Context, a bridge.GitReviewResolveBaseArgs) (gitreview.BaseResolution, error) {
	var out gitreview.BaseResolution
	err := s.c.Call(ctx, "GitService.ReviewResolveBase", []any{a}, &out)
	return out, err
}

func (s *GitService) ReviewSnapshot(ctx context.Context, a bridge.GitReviewSnapshotArgs) (gitsession.ReviewSnapshotResult, error) {
	var out gitsession.ReviewSnapshotResult
	err := s.c.Call(ctx, "GitService.ReviewSnapshot", []any{a}, &out)
	return out, err
}

func (s *GitService) SearchRun(ctx context.Context, a bridge.GitSearchRunArgs) (gitrpc.SearchRunResult, error) {
	var out gitrpc.SearchRunResult
	err := s.c.Call(ctx, "GitService.SearchRun", []any{a}, &out)
	return out, err
}

func (s *GitService) StashList(ctx context.Context, a bridge.GitStashListArgs) (gitrpc.StashListResult, error) {
	var out gitrpc.StashListResult
	err := s.c.Call(ctx, "GitService.StashList", []any{a}, &out)
	return out, err
}

func (s *GitService) StashShow(ctx context.Context, a bridge.GitStashShowArgs) (gitsession.StashShowResult, error) {
	var out gitsession.StashShowResult
	err := s.c.Call(ctx, "GitService.StashShow", []any{a}, &out)
	return out, err
}

func (s *GitService) StatusGet(ctx context.Context, a bridge.GitStatusGetArgs) (gitpreflight.StatusSummary, error) {
	var out gitpreflight.StatusSummary
	err := s.c.Call(ctx, "GitService.StatusGet", []any{a}, &out)
	return out, err
}

func (s *GitService) WorkingDetail(ctx context.Context, a bridge.GitWorkingDetailArgs) (gitrpc.WorkingDetailResult, error) {
	var out gitrpc.WorkingDetailResult
	err := s.c.Call(ctx, "GitService.WorkingDetail", []any{a}, &out)
	return out, err
}

func (s *GitService) WorktreeList(ctx context.Context, a bridge.GitWorktreeListArgs) (gitrpc.WorktreeListResult, error) {
	var out gitrpc.WorktreeListResult
	err := s.c.Call(ctx, "GitService.WorktreeList", []any{a}, &out)
	return out, err
}

// HostsService is the bound service of that name.
type HostsService struct{ c Caller }

func (s *HostsService) Add(args bridge.HostFieldsArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(context.Background(), "HostsService.Add", []any{args}, &out)
	return out, err
}

func (s *HostsService) Build(ctx context.Context, args bridge.HostIDArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(ctx, "HostsService.Build", []any{args}, &out)
	return out, err
}

func (s *HostsService) BuildLog(args bridge.HostIDArgs) (string, error) {
	var out string
	err := s.c.Call(context.Background(), "HostsService.BuildLog", []any{args}, &out)
	return out, err
}

func (s *HostsService) List() ([]bridge.HostView, error) {
	var out []bridge.HostView
	err := s.c.Call(context.Background(), "HostsService.List", nil, &out)
	return out, err
}

func (s *HostsService) Ops(args bridge.HostIDArgs) ([]bridge.HostOpView, error) {
	var out []bridge.HostOpView
	err := s.c.Call(context.Background(), "HostsService.Ops", []any{args}, &out)
	return out, err
}

func (s *HostsService) Recreate(ctx context.Context, args bridge.HostIDArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(ctx, "HostsService.Recreate", []any{args}, &out)
	return out, err
}

func (s *HostsService) Remove(ctx context.Context, args bridge.HostIDArgs) error {
	return s.c.Call(ctx, "HostsService.Remove", []any{args}, nil)
}

func (s *HostsService) Start(ctx context.Context, args bridge.HostIDArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(ctx, "HostsService.Start", []any{args}, &out)
	return out, err
}

func (s *HostsService) Stop(ctx context.Context, args bridge.HostIDArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(ctx, "HostsService.Stop", []any{args}, &out)
	return out, err
}

func (s *HostsService) Update(args bridge.UpdateHostArgs) (bridge.HostView, error) {
	var out bridge.HostView
	err := s.c.Call(context.Background(), "HostsService.Update", []any{args}, &out)
	return out, err
}

// KeepAwakeService is the bound service of that name.
type KeepAwakeService struct{ c Caller }

func (s *KeepAwakeService) SetManual(args bridge.KeepAwakeSetManualArgs) bridge.KeepAwakeStatus {
	var out bridge.KeepAwakeStatus
	if err := s.c.Call(context.Background(), "KeepAwakeService.SetManual", []any{args}, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *KeepAwakeService) Status() bridge.KeepAwakeStatus {
	var out bridge.KeepAwakeStatus
	if err := s.c.Call(context.Background(), "KeepAwakeService.Status", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

// LayoutService is the bound service of that name.
type LayoutService struct{ c Caller }

func (s *LayoutService) GetAll() (model.Layout, error) {
	var out model.Layout
	err := s.c.Call(context.Background(), "LayoutService.GetAll", nil, &out)
	return out, err
}

func (s *LayoutService) Set(args bridge.LayoutSetArgs) (model.Layout, error) {
	var out model.Layout
	err := s.c.Call(context.Background(), "LayoutService.Set", []any{args}, &out)
	return out, err
}

// LifecycleService is the bound service of that name.
type LifecycleService struct{ c Caller }

func (s *LifecycleService) CancelQuit() {
	if err := s.c.Call(context.Background(), "LifecycleService.CancelQuit", nil, nil); err != nil {
		s.c.Broke(err)
	}
}

func (s *LifecycleService) CloseDiscarding(args bridge.LifecycleWindowArgs) error {
	return s.c.Call(context.Background(), "LifecycleService.CloseDiscarding", []any{args}, nil)
}

func (s *LifecycleService) ConfirmQuit(args bridge.LifecycleConfirmQuitArgs) error {
	return s.c.Call(context.Background(), "LifecycleService.ConfirmQuit", []any{args}, nil)
}

func (s *LifecycleService) Flushed(args bridge.LifecycleFlushedArgs) {
	if err := s.c.Call(context.Background(), "LifecycleService.Flushed", []any{args}, nil); err != nil {
		s.c.Broke(err)
	}
}

func (s *LifecycleService) QuitStatus() (shell.QuitStatus, error) {
	var out shell.QuitStatus
	err := s.c.Call(context.Background(), "LifecycleService.QuitStatus", nil, &out)
	return out, err
}

func (s *LifecycleService) SetUnsaved(args bridge.LifecycleSetUnsavedArgs) error {
	return s.c.Call(context.Background(), "LifecycleService.SetUnsaved", []any{args}, nil)
}

func (s *LifecycleService) WindowFlushed(args bridge.LifecycleWindowFlushedArgs) {
	if err := s.c.Call(context.Background(), "LifecycleService.WindowFlushed", []any{args}, nil); err != nil {
		s.c.Broke(err)
	}
}

// LinkService is the bound service of that name.
type LinkService struct{ c Caller }

func (s *LinkService) OpenExternal(args bridge.LinkOpenExternalArgs) error {
	return s.c.Call(context.Background(), "LinkService.OpenExternal", []any{args}, nil)
}

// LlmPromptsService is the bound service of that name.
type LlmPromptsService struct{ c Caller }

func (s *LlmPromptsService) List() (llmprompts.PromptList, error) {
	var out llmprompts.PromptList
	err := s.c.Call(context.Background(), "LlmPromptsService.List", nil, &out)
	return out, err
}

func (s *LlmPromptsService) Preview(args llmprompts.PreviewArgs) (llmprompts.PromptPreview, error) {
	var out llmprompts.PromptPreview
	err := s.c.Call(context.Background(), "LlmPromptsService.Preview", []any{args}, &out)
	return out, err
}

func (s *LlmPromptsService) Save(args llmprompts.SaveArgs) (llmprompts.PromptList, error) {
	var out llmprompts.PromptList
	err := s.c.Call(context.Background(), "LlmPromptsService.Save", []any{args}, &out)
	return out, err
}

// MobileAccessService is the bound service of that name.
type MobileAccessService struct{ c Caller }

func (s *MobileAccessService) Approve(args bridge.MobileIDArgs) (bridge.MobilePairingActionResult, error) {
	var out bridge.MobilePairingActionResult
	err := s.c.Call(context.Background(), "MobileAccessService.Approve", []any{args}, &out)
	return out, err
}

func (s *MobileAccessService) Deny(args bridge.MobileIDArgs) (bridge.MobilePairingActionResult, error) {
	var out bridge.MobilePairingActionResult
	err := s.c.Call(context.Background(), "MobileAccessService.Deny", []any{args}, &out)
	return out, err
}

func (s *MobileAccessService) Devices() ([]model.MobileDevice, error) {
	var out []model.MobileDevice
	err := s.c.Call(context.Background(), "MobileAccessService.Devices", nil, &out)
	return out, err
}

func (s *MobileAccessService) ForgetNetwork() (bridge.MobileStatus, error) {
	var out bridge.MobileStatus
	err := s.c.Call(context.Background(), "MobileAccessService.ForgetNetwork", nil, &out)
	return out, err
}

func (s *MobileAccessService) LaunchOpened(args bridge.MobileLaunchOpenedArgs) error {
	return s.c.Call(context.Background(), "MobileAccessService.LaunchOpened", []any{args}, nil)
}

func (s *MobileAccessService) PendingPairing() bridge.MobilePairingSnapshot {
	var out bridge.MobilePairingSnapshot
	if err := s.c.Call(context.Background(), "MobileAccessService.PendingPairing", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *MobileAccessService) ReclaimTerminal(args bridge.MobileReclaimArgs) error {
	return s.c.Call(context.Background(), "MobileAccessService.ReclaimTerminal", []any{args}, nil)
}

func (s *MobileAccessService) Revoke(args bridge.MobileIDArgs) error {
	return s.c.Call(context.Background(), "MobileAccessService.Revoke", []any{args}, nil)
}

func (s *MobileAccessService) SetAgentInputEnabled(args bridge.MobileSetAgentInputArgs) (bridge.MobileStatus, error) {
	var out bridge.MobileStatus
	err := s.c.Call(context.Background(), "MobileAccessService.SetAgentInputEnabled", []any{args}, &out)
	return out, err
}

func (s *MobileAccessService) SetDevicePermissions(args bridge.MobileDevicePermissionsArgs) error {
	return s.c.Call(context.Background(), "MobileAccessService.SetDevicePermissions", []any{args}, nil)
}

func (s *MobileAccessService) SetEnabled(args bridge.MobileSetEnabledArgs) (bridge.MobileStatus, error) {
	var out bridge.MobileStatus
	err := s.c.Call(context.Background(), "MobileAccessService.SetEnabled", []any{args}, &out)
	return out, err
}

func (s *MobileAccessService) SetPort(args bridge.MobileSetPortArgs) (bridge.MobileStatus, error) {
	var out bridge.MobileStatus
	err := s.c.Call(context.Background(), "MobileAccessService.SetPort", []any{args}, &out)
	return out, err
}

func (s *MobileAccessService) Status() bridge.MobileStatus {
	var out bridge.MobileStatus
	if err := s.c.Call(context.Background(), "MobileAccessService.Status", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *MobileAccessService) TerminalHolds() []mobileterm.Hold {
	var out []mobileterm.Hold
	if err := s.c.Call(context.Background(), "MobileAccessService.TerminalHolds", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *MobileAccessService) TrustCurrentNetwork() (bridge.MobileStatus, error) {
	var out bridge.MobileStatus
	err := s.c.Call(context.Background(), "MobileAccessService.TrustCurrentNetwork", nil, &out)
	return out, err
}

// OpenedFilesService is the bound service of that name.
type OpenedFilesService struct{ c Caller }

func (s *OpenedFilesService) IsFilesWindow(args bridge.OpenedFilesWindowArgs) (bool, error) {
	var out bool
	err := s.c.Call(context.Background(), "OpenedFilesService.IsFilesWindow", []any{args}, &out)
	return out, err
}

func (s *OpenedFilesService) Pending(args bridge.OpenedFilesPendingArgs) ([]openedfiles.Target, error) {
	var out []openedfiles.Target
	err := s.c.Call(context.Background(), "OpenedFilesService.Pending", []any{args}, &out)
	return out, err
}

func (s *OpenedFilesService) Read(args bridge.OpenedFilesReadArgs) (codeworkspace.FileContent, error) {
	var out codeworkspace.FileContent
	err := s.c.Call(context.Background(), "OpenedFilesService.Read", []any{args}, &out)
	return out, err
}

func (s *OpenedFilesService) TerminalOpen(args bridge.OpenedFilesTerminalOpenArgs) error {
	return s.c.Call(context.Background(), "OpenedFilesService.TerminalOpen", []any{args}, nil)
}

func (s *OpenedFilesService) TerminalResolve(args bridge.OpenedFilesTerminalResolveArgs) (bridge.OpenedFilesTerminalResolveResult, error) {
	var out bridge.OpenedFilesTerminalResolveResult
	err := s.c.Call(context.Background(), "OpenedFilesService.TerminalResolve", []any{args}, &out)
	return out, err
}

func (s *OpenedFilesService) Write(args bridge.OpenedFilesWriteArgs) (bridge.CodeWorkspaceWriteResult, error) {
	var out bridge.CodeWorkspaceWriteResult
	err := s.c.Call(context.Background(), "OpenedFilesService.Write", []any{args}, &out)
	return out, err
}

// OpsService is the bound service of that name.
type OpsService struct{ c Caller }

func (s *OpsService) Cancel(args bridge.OpsCancelArgs) error {
	return s.c.Call(context.Background(), "OpsService.Cancel", []any{args}, nil)
}

func (s *OpsService) Recent(args bridge.OpsRecentArgs) ([]oplog.Record, error) {
	var out []oplog.Record
	err := s.c.Call(context.Background(), "OpsService.Recent", []any{args}, &out)
	return out, err
}

// PromptsService is the bound service of that name.
type PromptsService struct{ c Caller }

func (s *PromptsService) Claim(args prompts.ClaimArgs) error {
	return s.c.Call(context.Background(), "PromptsService.Claim", []any{args}, nil)
}

func (s *PromptsService) Dismiss(args prompts.IDArgs) error {
	return s.c.Call(context.Background(), "PromptsService.Dismiss", []any{args}, nil)
}

func (s *PromptsService) List() ([]prompts.Routed, error) {
	var out []prompts.Routed
	err := s.c.Call(context.Background(), "PromptsService.List", nil, &out)
	return out, err
}

func (s *PromptsService) MainWindow() (string, error) {
	var out string
	err := s.c.Call(context.Background(), "PromptsService.MainWindow", nil, &out)
	return out, err
}

func (s *PromptsService) Raise(args prompts.RaiseArgs) error {
	return s.c.Call(context.Background(), "PromptsService.Raise", []any{args}, nil)
}

func (s *PromptsService) SendTest() error {
	return s.c.Call(context.Background(), "PromptsService.SendTest", nil, nil)
}

// ProofService is the bound service of that name.
type ProofService struct{ c Caller }

func (s *ProofService) AddShotClip(args bridge.ProofAddShotClipArgs) error {
	return s.c.Call(context.Background(), "ProofService.AddShotClip", []any{args}, nil)
}

func (s *ProofService) ChooseShotLocation() (bridge.ProofChooseShotLocationResult, error) {
	var out bridge.ProofChooseShotLocationResult
	err := s.c.Call(context.Background(), "ProofService.ChooseShotLocation", nil, &out)
	return out, err
}

func (s *ProofService) CloseShotClip(args bridge.ProofShotClipArgs) error {
	return s.c.Call(context.Background(), "ProofService.CloseShotClip", []any{args}, nil)
}

func (s *ProofService) CloseShotFolder(args bridge.ProofShotFolderArgs) error {
	return s.c.Call(context.Background(), "ProofService.CloseShotFolder", []any{args}, nil)
}

func (s *ProofService) CommitShotClip(args bridge.ProofShotClipArgs) (bridge.ProofCommitShotClipResult, error) {
	var out bridge.ProofCommitShotClipResult
	err := s.c.Call(context.Background(), "ProofService.CommitShotClip", []any{args}, &out)
	return out, err
}

func (s *ProofService) Delete(args bridge.ProofSessionArgs) error {
	return s.c.Call(context.Background(), "ProofService.Delete", []any{args}, nil)
}

func (s *ProofService) OpenFolder(args bridge.ProofSessionArgs) error {
	return s.c.Call(context.Background(), "ProofService.OpenFolder", []any{args}, nil)
}

func (s *ProofService) OpenShotClip() (bridge.ProofShotClipResult, error) {
	var out bridge.ProofShotClipResult
	err := s.c.Call(context.Background(), "ProofService.OpenShotClip", nil, &out)
	return out, err
}

func (s *ProofService) OpenShotFolder(args bridge.ProofOpenShotFolderArgs) (bridge.ProofShotFolderResult, error) {
	var out bridge.ProofShotFolderResult
	err := s.c.Call(context.Background(), "ProofService.OpenShotFolder", []any{args}, &out)
	return out, err
}

func (s *ProofService) OpenWindow(args bridge.ProofOpenArgs) (bridge.ProofOpenResult, error) {
	var out bridge.ProofOpenResult
	err := s.c.Call(context.Background(), "ProofService.OpenWindow", []any{args}, &out)
	return out, err
}

func (s *ProofService) ResetShotLocation() (bridge.ProofShotLocation, error) {
	var out bridge.ProofShotLocation
	err := s.c.Call(context.Background(), "ProofService.ResetShotLocation", nil, &out)
	return out, err
}

func (s *ProofService) RevealFolder(args bridge.ProofSessionArgs) error {
	return s.c.Call(context.Background(), "ProofService.RevealFolder", []any{args}, nil)
}

func (s *ProofService) RevealShotFolder(args bridge.ProofShotFolderArgs) error {
	return s.c.Call(context.Background(), "ProofService.RevealShotFolder", []any{args}, nil)
}

func (s *ProofService) SavePngTo(args bridge.ProofSavePngToArgs) (bridge.ProofSavePngToResult, error) {
	var out bridge.ProofSavePngToResult
	err := s.c.Call(context.Background(), "ProofService.SavePngTo", []any{args}, &out)
	return out, err
}

func (s *ProofService) Session(args bridge.ProofSessionArgs) (proof.Detail, error) {
	var out proof.Detail
	err := s.c.Call(context.Background(), "ProofService.Session", []any{args}, &out)
	return out, err
}

func (s *ProofService) SetViewState(args bridge.ProofSetViewStateArgs) error {
	return s.c.Call(context.Background(), "ProofService.SetViewState", []any{args}, nil)
}

func (s *ProofService) ShotClipboard() (bridge.ProofShotClipboard, error) {
	var out bridge.ProofShotClipboard
	err := s.c.Call(context.Background(), "ProofService.ShotClipboard", nil, &out)
	return out, err
}

func (s *ProofService) ShotLocation() (bridge.ProofShotLocation, error) {
	var out bridge.ProofShotLocation
	err := s.c.Call(context.Background(), "ProofService.ShotLocation", nil, &out)
	return out, err
}

func (s *ProofService) Step(args bridge.ProofStepArgs) (proof.StepDetail, error) {
	var out proof.StepDetail
	err := s.c.Call(context.Background(), "ProofService.Step", []any{args}, &out)
	return out, err
}

func (s *ProofService) ViewState(args bridge.ProofRevArgs) ([]proof.ViewStateEntry, error) {
	var out []proof.ViewStateEntry
	err := s.c.Call(context.Background(), "ProofService.ViewState", []any{args}, &out)
	return out, err
}

func (s *ProofService) WindowTarget(args bridge.ProofWindowKeyArgs) (bridge.ProofWindowTarget, error) {
	var out bridge.ProofWindowTarget
	err := s.c.Call(context.Background(), "ProofService.WindowTarget", []any{args}, &out)
	return out, err
}

// RepoConfigService is the bound service of that name.
type RepoConfigService struct{ c Caller }

func (s *RepoConfigService) File(args repocfg.FileArgs) (repocfg.FileView, error) {
	var out repocfg.FileView
	err := s.c.Call(context.Background(), "RepoConfigService.File", []any{args}, &out)
	return out, err
}

func (s *RepoConfigService) Form(args repocfg.FormArgs) (configfs.FormResult, error) {
	var out configfs.FormResult
	err := s.c.Call(context.Background(), "RepoConfigService.Form", []any{args}, &out)
	return out, err
}

func (s *RepoConfigService) List() (repocfg.ListView, error) {
	var out repocfg.ListView
	err := s.c.Call(context.Background(), "RepoConfigService.List", nil, &out)
	return out, err
}

func (s *RepoConfigService) SaveFile(args repocfg.SaveArgs) (repocfg.FileView, error) {
	var out repocfg.FileView
	err := s.c.Call(context.Background(), "RepoConfigService.SaveFile", []any{args}, &out)
	return out, err
}

// ScriptRunsService is the bound service of that name.
type ScriptRunsService struct{ c Caller }

func (s *ScriptRunsService) ConfirmAccept(args scriptruns.ConfirmArgs) (scriptruns.Started, error) {
	var out scriptruns.Started
	err := s.c.Call(context.Background(), "ScriptRunsService.ConfirmAccept", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) ConfirmDecline(args scriptruns.IDArgs) error {
	return s.c.Call(context.Background(), "ScriptRunsService.ConfirmDecline", []any{args}, nil)
}

func (s *ScriptRunsService) Get(args scriptruns.IDArgs) (scriptruns.Run, error) {
	var out scriptruns.Run
	err := s.c.Call(context.Background(), "ScriptRunsService.Get", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) List(args scriptruns.ListArgs) ([]scriptruns.Run, error) {
	var out []scriptruns.Run
	err := s.c.Call(context.Background(), "ScriptRunsService.List", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) McpServers() (agentcfg.ServerList, error) {
	var out agentcfg.ServerList
	err := s.c.Call(context.Background(), "ScriptRunsService.McpServers", nil, &out)
	return out, err
}

func (s *ScriptRunsService) NextFires(args scriptruns.NextFiresArgs) ([]int64, error) {
	var out []int64
	err := s.c.Call(context.Background(), "ScriptRunsService.NextFires", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) Preview(args scriptruns.RunArgs) (scriptruns.Preview, error) {
	var out scriptruns.Preview
	err := s.c.Call(context.Background(), "ScriptRunsService.Preview", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) ReadLog(args scriptruns.ReadLogArgs) (scriptruns.LogPage, error) {
	var out scriptruns.LogPage
	err := s.c.Call(context.Background(), "ScriptRunsService.ReadLog", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) ResolveDir(args scriptruns.ResolveDirArgs) (scripts.Dir, error) {
	var out scripts.Dir
	err := s.c.Call(context.Background(), "ScriptRunsService.ResolveDir", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) Restore(args scriptruns.RestoreArgs) (scriptruns.RestoreResult, error) {
	var out scriptruns.RestoreResult
	err := s.c.Call(context.Background(), "ScriptRunsService.Restore", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) RestoreDismiss() error {
	return s.c.Call(context.Background(), "ScriptRunsService.RestoreDismiss", nil, nil)
}

func (s *ScriptRunsService) RestoreState() (scriptruns.RestoreState, error) {
	var out scriptruns.RestoreState
	err := s.c.Call(context.Background(), "ScriptRunsService.RestoreState", nil, &out)
	return out, err
}

func (s *ScriptRunsService) Resume(args scriptruns.IDArgs) (scriptruns.Started, error) {
	var out scriptruns.Started
	err := s.c.Call(context.Background(), "ScriptRunsService.Resume", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) ResumeCommand(args scriptruns.ResumeCommandArgs) (scriptruns.ResumeLaunch, error) {
	var out scriptruns.ResumeLaunch
	err := s.c.Call(context.Background(), "ScriptRunsService.ResumeCommand", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) RunScheduleNow(args scriptruns.ScheduleStartArgs) (scriptruns.Started, error) {
	var out scriptruns.Started
	err := s.c.Call(context.Background(), "ScriptRunsService.RunScheduleNow", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) SchedulePreview(args scriptruns.ScheduleArgs) (scriptruns.Preview, error) {
	var out scriptruns.Preview
	err := s.c.Call(context.Background(), "ScriptRunsService.SchedulePreview", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) Start(args scriptruns.StartArgs) (scriptruns.Started, error) {
	var out scriptruns.Started
	err := s.c.Call(context.Background(), "ScriptRunsService.Start", []any{args}, &out)
	return out, err
}

func (s *ScriptRunsService) Stop(args scriptruns.IDArgs) error {
	return s.c.Call(context.Background(), "ScriptRunsService.Stop", []any{args}, nil)
}

// SessionRestoreService is the bound service of that name.
type SessionRestoreService struct{ c Caller }

func (s *SessionRestoreService) Claim(ctx context.Context) (bool, error) {
	var out bool
	err := s.c.Call(ctx, "SessionRestoreService.Claim", nil, &out)
	return out, err
}

func (s *SessionRestoreService) Close(ctx context.Context) error {
	return s.c.Call(ctx, "SessionRestoreService.Close", nil, nil)
}

func (s *SessionRestoreService) Restore(ctx context.Context, args sessionrestore.Args) (sessionrestore.Result, error) {
	var out sessionrestore.Result
	err := s.c.Call(ctx, "SessionRestoreService.Restore", []any{args}, &out)
	return out, err
}

func (s *SessionRestoreService) State(ctx context.Context) (sessionrestore.State, error) {
	var out sessionrestore.State
	err := s.c.Call(ctx, "SessionRestoreService.State", nil, &out)
	return out, err
}

// SettingsService is the bound service of that name.
type SettingsService struct{ c Caller }

func (s *SettingsService) GetAll() (model.Settings, error) {
	var out model.Settings
	err := s.c.Call(context.Background(), "SettingsService.GetAll", nil, &out)
	return out, err
}

func (s *SettingsService) Set(args bridge.SettingsSetArgs) (model.Settings, error) {
	var out model.Settings
	err := s.c.Call(context.Background(), "SettingsService.Set", []any{args}, &out)
	return out, err
}

// TabsService is the bound service of that name.
type TabsService struct{ c Caller }

func (s *TabsService) Capabilities() bridge.TabCaps {
	var out bridge.TabCaps
	if err := s.c.Call(context.Background(), "TabsService.Capabilities", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *TabsService) CloseEmptyWindow(args bridge.TabsListArgs) (bool, error) {
	var out bool
	err := s.c.Call(context.Background(), "TabsService.CloseEmptyWindow", []any{args}, &out)
	return out, err
}

func (s *TabsService) Inbound(args bridge.TabsListArgs) ([]bridge.TabInbound, error) {
	var out []bridge.TabInbound
	err := s.c.Call(context.Background(), "TabsService.Inbound", []any{args}, &out)
	return out, err
}

func (s *TabsService) List(args bridge.TabsListArgs) ([]model.TabRecord, error) {
	var out []model.TabRecord
	err := s.c.Call(context.Background(), "TabsService.List", []any{args}, &out)
	return out, err
}

func (s *TabsService) Move(args bridge.TabsMoveArgs) (bridge.TabsMoveResult, error) {
	var out bridge.TabsMoveResult
	err := s.c.Call(context.Background(), "TabsService.Move", []any{args}, &out)
	return out, err
}

func (s *TabsService) Save(args bridge.TabsSaveArgs) error {
	return s.c.Call(context.Background(), "TabsService.Save", []any{args}, nil)
}

func (s *TabsService) Targets(args bridge.TabsListArgs) ([]bridge.TabWindowTarget, error) {
	var out []bridge.TabWindowTarget
	err := s.c.Call(context.Background(), "TabsService.Targets", []any{args}, &out)
	return out, err
}

// TerminalService is the bound service of that name.
type TerminalService struct{ c Caller }

func (s *TerminalService) Adopt(args terminal.AdoptArgs) (terminal.AdoptResult, error) {
	var out terminal.AdoptResult
	err := s.c.Call(context.Background(), "TerminalService.Adopt", []any{args}, &out)
	return out, err
}

func (s *TerminalService) AgentSessions() bridge.AgentSessionsEvent {
	var out bridge.AgentSessionsEvent
	if err := s.c.Call(context.Background(), "TerminalService.AgentSessions", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *TerminalService) Claim(args terminal.AdoptArgs) (terminal.AdoptResult, error) {
	var out terminal.AdoptResult
	err := s.c.Call(context.Background(), "TerminalService.Claim", []any{args}, &out)
	return out, err
}

func (s *TerminalService) Close(args terminal.CloseArgs) error {
	return s.c.Call(context.Background(), "TerminalService.Close", []any{args}, nil)
}

func (s *TerminalService) DefaultCwd() terminal.DefaultCwdResult {
	var out terminal.DefaultCwdResult
	if err := s.c.Call(context.Background(), "TerminalService.DefaultCwd", nil, &out); err != nil {
		s.c.Broke(err)
	}
	return out
}

func (s *TerminalService) Hold(args terminal.HoldArgs) (terminal.HoldResult, error) {
	var out terminal.HoldResult
	err := s.c.Call(context.Background(), "TerminalService.Hold", []any{args}, &out)
	return out, err
}

func (s *TerminalService) Open(args terminal.OpenArgs) (terminal.OpenResult, error) {
	var out terminal.OpenResult
	err := s.c.Call(context.Background(), "TerminalService.Open", []any{args}, &out)
	return out, err
}

func (s *TerminalService) Release(args terminal.HoldArgs) error {
	return s.c.Call(context.Background(), "TerminalService.Release", []any{args}, nil)
}

func (s *TerminalService) Resize(args terminal.ResizeArgs) error {
	return s.c.Call(context.Background(), "TerminalService.Resize", []any{args}, nil)
}

func (s *TerminalService) Write(args terminal.WriteArgs) error {
	return s.c.Call(context.Background(), "TerminalService.Write", []any{args}, nil)
}

// UpdateService is the bound service of that name.
type UpdateService struct{ c Caller }

func (s *UpdateService) CancelInstall() error {
	return s.c.Call(context.Background(), "UpdateService.CancelInstall", nil, nil)
}

func (s *UpdateService) Check(ctx context.Context) (bridge.UpdateStatus, error) {
	var out bridge.UpdateStatus
	err := s.c.Call(ctx, "UpdateService.Check", nil, &out)
	return out, err
}

func (s *UpdateService) InstallUpdate(ctx context.Context) error {
	return s.c.Call(ctx, "UpdateService.InstallUpdate", nil, nil)
}

func (s *UpdateService) Status(ctx context.Context) (bridge.UpdateStatus, error) {
	var out bridge.UpdateStatus
	err := s.c.Call(ctx, "UpdateService.Status", nil, &out)
	return out, err
}

// WindowsService is the bound service of that name.
type WindowsService struct{ c Caller }

func (s *WindowsService) Ensure(args windowsvc.EnsureArgs) (windowsvc.EnsureResult, error) {
	var out windowsvc.EnsureResult
	err := s.c.Call(context.Background(), "WindowsService.Ensure", []any{args}, &out)
	return out, err
}

func (s *WindowsService) OpenNew() error {
	return s.c.Call(context.Background(), "WindowsService.OpenNew", nil, nil)
}

func (s *WindowsService) SetMode(args windowsvc.SetModeArgs) error {
	return s.c.Call(context.Background(), "WindowsService.SetMode", []any{args}, nil)
}

// WorkService is the bound service of that name.
type WorkService struct{ c Caller }

func (s *WorkService) AskStopAll(args bridge.WorkHostArgs) error {
	return s.c.Call(context.Background(), "WorkService.AskStopAll", []any{args}, nil)
}

func (s *WorkService) DismissStopAll(args bridge.WorkHostArgs) error {
	return s.c.Call(context.Background(), "WorkService.DismissStopAll", []any{args}, nil)
}

func (s *WorkService) Live(ctx context.Context, args bridge.WorkHostArgs) (livework.Summary, error) {
	var out livework.Summary
	err := s.c.Call(ctx, "WorkService.Live", []any{args}, &out)
	return out, err
}

func (s *WorkService) StopAll(ctx context.Context, args bridge.WorkHostArgs) error {
	return s.c.Call(ctx, "WorkService.StopAll", []any{args}, nil)
}

// coreEvents has a new value of each channel's payload type; nil: the channel carries none.
var coreEvents = map[string]func() any{
	"kira:app:flushBeforeClose":       nil,
	"kira:window:flushBeforeClose":    nil,
	"kira:window:closeHeld":           nil,
	"kira:settings:changed":           func() any { return new(model.Settings) },
	"kira:layout:changed":             func() any { return new(model.Layout) },
	"kira:terminal:data":              func() any { return new(terminal.Event) },
	"kira:code:search":                func() any { return new(bridge.CodeSearchEvent) },
	"kira:menu:openSettings":          nil,
	"kira:menu:checkForUpdates":       nil,
	"kira:menu:toggleProjectPanel":    nil,
	"kira:menu:toggleOperationsPanel": nil,
	"kira:menu:tabNext":               nil,
	"kira:menu:tabPrev":               nil,
	"kira:menu:tabClose":              nil,
	"kira:menu:commandPalette":        nil,
	"kira:menu:viewFind":              nil,
	"kira:menu:reviewCode":            nil,
	"kira:menu:new":                   nil,
	"kira:menu:newAlternate":          nil,
	"kira:menu:import":                nil,
	"kira:menu:apiEnvironments":       nil,
	"kira:menu:newConnection":         nil,
	"kira:menu:newRequest":            nil,
	"kira:menu:importPostman":         nil,
	"kira:menu:importDataGrip":        nil,
	"kira:menu:viewRefresh":           nil,
	"kira:menu:viewRun":               nil,
	"kira:menu:viewRunAll":            nil,
	"kira:menu:viewFormat":            nil,
	"kira:keepAwake:changed":          func() any { return new(bridge.KeepAwakeStatus) },
	"kira:app:metrics":                func() any { return new(metrics.Sample) },
	"kira:scriptRuns:changed":         func() any { return new(scriptruns.Run) },
	"kira:scriptRunLog:appended":      func() any { return new(scriptruns.LogPush) },
	"kira:op:update":                  func() any { return new(oplog.Record) },
	"kira:op:batch":                   func() any { return new([]oplog.Record) },
	"kira:prompts:changed":            func() any { return new([]prompts.Routed) },
	"kira:prompts:reveal":             func() any { return new(bridge.PromptRevealEvent) },
	"kira:approvals:changed":          func() any { return new([]approvals.Item) },
	"kira:llmPrompts:changed":         func() any { return new(bridge.LlmPromptsChangedEvent) },
	"kira:agent:sessions":             func() any { return new(bridge.AgentSessionsEvent) },
	"kira:agent:event":                func() any { return new(harness.AgentEvent) },
	"kira:agent:revealTerminal":       func() any { return new(bridge.RevealTerminalEvent) },
	"kira:agent:revealTask":           func() any { return new(bridge.RevealTaskEvent) },
	"kira:agent:revealScriptRun":      func() any { return new(bridge.RevealScriptRunEvent) },
	"kira:agentContext:changed":       nil,
	"kira:agentSettings:changed":      nil,
	"kira:agent:usage":                func() any { return new(agentusage.Snapshot) },
	"kira:mobile:pairing":             func() any { return new(bridge.MobilePairingSnapshot) },
	"kira:mobile:devices":             func() any { return new([]model.MobileDevice) },
	"kira:mobile:status":              func() any { return new(bridge.MobileStatus) },
	"kira:mobile:openLaunch":          func() any { return new(bridge.WindowOpenLaunchEvent) },
	"kira:mobile:terminals":           func() any { return new([]mobileterm.Hold) },
	"kira:hosts:changed":              func() any { return new([]bridge.HostView) },
	"kira:customScripts:changed":      func() any { return new(scripts.Snapshot) },
	"kira:git:credential":             func() any { return new([]bridge.GitCredentialPrompt) },
	"kira:tabs:inbound":               nil,
	"kira:windows:changed":            nil,
	"kira:repoConfig:changed":         nil,
	"kira:configSync:changed":         func() any { return new(configsync.Status) },
	"kira:capture:item":               func() any { return new(bridge.CaptureItem) },
	"kira:capture:status":             func() any { return new(shell.HotkeyState) },
	"kira:openedFiles:arrived":        nil,
	"kira:proof:changed":              func() any { return new(proof.Changed) },
	"kira:engine:state":               nil,
	"kira:adetask:board":              func() any { return new(adewire.BoardChangedEvent) },
	"kira:adetask:workflows":          nil,
	"kira:adetask:repos":              nil,
	"kira:adetask:log":                func() any { return new(adewire.LogEvent) },
	"kira:adetask:sessions":           nil,
	"kira:adetask:openSession":        func() any { return new(adewire.OpenSessionEvent) },
	"kira:adetask:filesOpen":          func() any { return new(adewire.FileOpen) },
	"kira:adetask:reviewAgent":        nil,
	"kira:adetask:review":             func() any { return new(adewire.ReviewEvent) },
	"kira:docker:changed":             func() any { return new(docker.ChangedEvent) },
	"kira:docker:status":              func() any { return new(docker.Status) },
	"kira:docker:stats":               func() any { return new(docker.StatsEvent) },
	"kira:docker:logs":                func() any { return new(docker.LogsEvent) },
	"kira:docker:exec":                func() any { return new(terminal.Event) },
	"kira:docker:restore":             func() any { return new(docker.RestoreState) },
	"kira:git:repo.changed":           func() any { return new(gitsession.Event) },
	"kira:git:autoFetch.changed":      func() any { return new(gitsession.AutoFetchEvent) },
	"kira:git:remote.progress":        func() any { return new(gitsession.RemoteProgress) },
	"kira:git:repoSettings.changed":   func() any { return new(gitrpc.RepoSettingsChangedPayload) },
}

// CheckEvent reports a payload that is not of its channel's type, and a channel that has no row.
func CheckEvent(channel string, payload []byte) error {
	value, known := coreEvents[channel]
	if !known {
		value, known = blockEvents[channel]
	}
	switch {
	case !known:
		return fmt.Errorf("channel %q has no row", channel)
	case value == nil:
		if len(payload) > 0 && string(payload) != "null" {
			return fmt.Errorf("channel %q carries no payload, got %d bytes", channel, len(payload))
		}
		return nil
	}
	return jsonx.Strict(payload, value())
}
