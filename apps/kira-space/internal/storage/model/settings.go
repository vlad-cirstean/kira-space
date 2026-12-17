package model

import (
	"fmt"
	"regexp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/updates"
	"github.com/kirathecat/kira-studio/internal/appsettings"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// AdvancedSettings holds the advanced leaves, beside Agent.
type AdvancedSettings struct {
	// Validated against the shared appsettings.ValidLogLevel enum.
	GitLogLevel string `json:"gitLogLevel"`
	// NotifyPrompts posts an OS notification when a popup waits for an answer.
	NotifyPrompts bool `json:"notifyPrompts"`
	// OpLogRetentionDays prunes database ops older than this many days.
	OpLogRetentionDays int `json:"opLogRetentionDays"`
	// ExpensiveQueryRows is an estimated-rows-read threshold, never a cost unit.
	ExpensiveQueryRows int `json:"expensiveQueryRows"`
}

// Appearance embeds appsettings.Appearance plus InlineBlame and DateFormat, used only by this app's
// git module.
type Appearance struct {
	appsettings.Appearance
	InlineBlame bool   `json:"inlineBlame"`
	DateFormat  string `json:"dateFormat"`
}

// GitSettings holds the server-owned git leaves; windows disagreeing is unsafe (a force-push
// confirmation only one window enforces, a per-window auto-fetch cadence).
type GitSettings struct {
	ProtectedBranches []string `json:"protectedBranches"`
	// FetchAutoIntervalMinutes is minutes between automatic background fetches; 0 disables it.
	FetchAutoIntervalMinutes int `json:"fetchAutoIntervalMinutes"`
	// GitPath: this leaf was always classified server-owned.
	GitPath       string `json:"gitPath"`
	GraphFontSize int    `json:"graphFontSize"`
}

// AdeSettings holds the queue-board layout and history-window preferences, persisted across
// relaunch; the Plan reads them.
type AdeSettings struct {
	HistoryDays     int      `json:"historyDays"`
	OffDays         []string `json:"offDays"`
	WorkWeekendDays []string `json:"workWeekendDays"`
	WorkdayHours    float64  `json:"workdayHours"`
	SpanDayShare    float64  `json:"spanDayShare"`
	// HeadlessSettingSources is the claude -p --setting-sources scope: "all" (user, project, local)
	// or "user" (ignore repo-committed settings).
	HeadlessSettingSources string `json:"headlessSettingSources"`
}

// AgentSettings embeds appsettings.Agent (the provider both apps share) plus this app's agent
// leaves.
type AgentSettings struct {
	appsettings.Agent
	KeepAwakeWithAgents  bool `json:"keepAwakeWithAgents"`
	NotifyEnabled        bool `json:"notifyEnabled"`
	NotifyOnFinished     bool `json:"notifyOnFinished"`
	NotifyOnNeedsInput   bool `json:"notifyOnNeedsInput"`
	NotifyOnRunEnded     bool `json:"notifyOnRunEnded"`
	NotifyIncludeMessage bool `json:"notifyIncludeMessage"`
	// UsageEnabled gives new sessions the statusline wrapper and shows the 5-hour and weekly
	// windows in the ADE status bar.
	UsageEnabled bool `json:"usageEnabled"`
	// Owner rules: Kira adds no gate or approval the owner did not turn on.
	StopGate           bool `json:"stopGate"`
	ConfirmTaskCreate  bool `json:"confirmTaskCreate"`
	RejectStaleDrafts  bool `json:"rejectStaleDrafts"`
	ReviewDetailsEdits bool `json:"reviewDetailsEdits"`
	ReviewTaskWrites   bool `json:"reviewTaskWrites"`
	StepAgentsSpawn    bool `json:"stepAgentsSpawn"`
}

// DefaultAgentSettings mirrors settingsDomain.ts's agentSettingsSchema defaults.
func DefaultAgentSettings() AgentSettings {
	return AgentSettings{
		Agent: appsettings.DefaultAgent(), NotifyEnabled: true, NotifyOnFinished: true, NotifyOnNeedsInput: true, NotifyOnRunEnded: true,
		NotifyIncludeMessage: true, UsageEnabled: true, ReviewTaskWrites: true, StepAgentsSpawn: true,
	}
}

// Changed through bridge.MobileAccessService, which restarts the server when it is running.
type MobileSettings struct {
	Enabled bool `json:"enabled"`
	Port    int  `json:"port"`
	// AgentInput is the global switch for phones replying to agents and attaching to their
	// terminals; a device also needs its own can_agent_input flag.
	AgentInput bool `json:"agentInput"`
}

// DefaultCaptureHotkey is the clipboard capture chord: three keys, rare enough to grab globally.
const DefaultCaptureHotkey = "CmdOrCtrl+Shift+K"

// CaptureSettings is the clipboard capture hotkey.
type CaptureSettings struct {
	Enabled bool   `json:"enabled"`
	Hotkey  string `json:"hotkey"`
}

// DefaultCaptureSettings mirrors settingsDomain.ts's captureSettingsSchema defaults.
func DefaultCaptureSettings() CaptureSettings {
	return CaptureSettings{Enabled: true, Hotkey: DefaultCaptureHotkey}
}

// ValidCaptureHotkey reports whether s is a canonical global chord that no app menu accelerator
// uses.
func ValidCaptureHotkey(s string) bool {
	c, err := shell.ParseChord(s)
	return err == nil && c.Accelerator() == s && !c.ConflictsWithMenu()
}

// TrackingSettings is the tracked-update leaf: per item kind, which concepts count as a meaningful
// change; missing ones read the catalog default.
type TrackingSettings struct {
	ChangeRequest map[string]bool `json:"changeRequest"`
	Branch        map[string]bool `json:"branch"`
}

// DefaultTrackingSettings builds every concept's default from updates.Catalog.
func DefaultTrackingSettings() TrackingSettings {
	return TrackingSettings{
		ChangeRequest: trackingDefaults(updates.KindChangeRequest),
		Branch:        trackingDefaults(updates.KindBranch),
	}
}

func trackingDefaults(kind string) map[string]bool {
	cs := updates.Concepts(kind)
	out := make(map[string]bool, len(cs))
	for _, c := range cs {
		out[c.ID] = c.Default
	}
	return out
}

// OverlayTracking returns kind's catalog defaults with stored's known keys on top; unknown keys
// drop.
func OverlayTracking(kind string, stored map[string]bool) map[string]bool {
	out := trackingDefaults(kind)
	for id, v := range stored {
		if _, ok := out[id]; ok {
			out[id] = v
		}
	}
	return out
}

type Settings struct {
	Appearance Appearance       `json:"appearance"`
	Advanced   AdvancedSettings `json:"advanced"`
	Git        GitSettings      `json:"git"`
	Ade        AdeSettings      `json:"ade"`
	Mobile     MobileSettings   `json:"mobile"`
	Capture    CaptureSettings  `json:"capture"`
	Agent      AgentSettings    `json:"agent"`
	Tracking   TrackingSettings `json:"tracking"`
	Data       DataSettings     `json:"data"`
	Cache      CacheSettings    `json:"cache"`
	Api        ApiSettings      `json:"api"`
	DbMcp      DbMcpSettings    `json:"dbMcp"`
}

// DefaultMobileSettings mirrors settingsDomain.ts's mobileSettingsSchema defaults.
func DefaultMobileSettings() MobileSettings {
	return MobileSettings{Enabled: false, Port: 7790, AgentInput: false}
}

// DefaultGitSettings returns the three-pattern protected-branches default.
func DefaultGitSettings() GitSettings {
	return GitSettings{
		ProtectedBranches:        []string{"main", "master", "release/*"},
		FetchAutoIntervalMinutes: 0,
		GitPath:                  "",
		GraphFontSize:            0,
	}
}

// DefaultAdeSettings mirrors settingsDomain.ts's own adeSettingsSchema defaults.
func DefaultAdeSettings() AdeSettings {
	return AdeSettings{
		HistoryDays:     14,
		OffDays:         []string{},
		WorkWeekendDays: []string{},
		WorkdayHours:    6,
		SpanDayShare:    0.5,

		HeadlessSettingSources: "all",
	}
}

// DefaultSettings mirrors the Appearance/Advanced/Git/Ade slice of
// packages/shared/domain/settings.ts's defaultSettings.
func DefaultSettings() Settings {
	return Settings{
		Appearance: Appearance{
			Appearance:  appsettings.DefaultAppearance(),
			InlineBlame: true,
			DateFormat:  "relative",
		},
		Advanced: AdvancedSettings{GitLogLevel: "info", NotifyPrompts: true, OpLogRetentionDays: 30, ExpensiveQueryRows: 100_000},
		Git:      DefaultGitSettings(),
		Ade:      DefaultAdeSettings(),
		Mobile:   DefaultMobileSettings(),
		Capture:  DefaultCaptureSettings(),
		Agent:    DefaultAgentSettings(),
		Tracking: DefaultTrackingSettings(),
		Data:     DataSettings{DefaultPageSize: 100},
		Cache:    CacheSettings{L2BudgetMb: 64},
		Api: ApiSettings{
			HTTPVersion:      "2",
			RequestTimeoutMs: 0,
			MaxResponseMb:    5,
			SSLVerify:        true,
			FollowRedirects:  true,
			MaxRedirects:     10,
			DisableCookieJar: true,
		},
		DbMcp: DbMcpSettings{ServerEnabled: false, PreviewResponses: false, FocusOnApproval: true, ExecRules: []execrules.Rule{}, ExecDefaults: map[string]execcmd.Levels{}, ExecReview: map[string]execcmd.ReviewClasses{}, ExecUnknown: string(execcmd.Allow), KeptRetentionMinutes: 60},
	}
}

// AdvancedPatch mirrors AdvancedSettings' own `.partial()` shape.
type AdvancedPatch struct {
	GitLogLevel        *string `json:"gitLogLevel,omitempty"`
	NotifyPrompts      *bool   `json:"notifyPrompts,omitempty"`
	OpLogRetentionDays *int    `json:"opLogRetentionDays,omitempty"`
	ExpensiveQueryRows *int    `json:"expensiveQueryRows,omitempty"`
}

// AppearancePatch embeds appsettings.AppearancePatch for the shared leaves plus
// InlineBlame/DateFormat, like AdvancedPatch.
type AppearancePatch struct {
	appsettings.AppearancePatch
	InlineBlame *bool   `json:"inlineBlame,omitempty"`
	DateFormat  *string `json:"dateFormat,omitempty"`
}

// ValidDateFormat reports whether v is "relative" or "absolute".
func ValidDateFormat(v string) bool {
	return v == "relative" || v == "absolute"
}

// GitPatch mirrors GitSettings' own `.partial()` shape.
type GitPatch struct {
	ProtectedBranches        *[]string `json:"protectedBranches,omitempty"`
	FetchAutoIntervalMinutes *int      `json:"fetchAutoIntervalMinutes,omitempty"`
	GitPath                  *string   `json:"gitPath,omitempty"`
	GraphFontSize            *int      `json:"graphFontSize,omitempty"`
}

// AdePatch mirrors AdeSettings' own `.partial()` shape.
type AdePatch struct {
	HistoryDays     *int      `json:"historyDays,omitempty"`
	OffDays         *[]string `json:"offDays,omitempty"`
	WorkWeekendDays *[]string `json:"workWeekendDays,omitempty"`
	WorkdayHours    *float64  `json:"workdayHours,omitempty"`
	SpanDayShare    *float64  `json:"spanDayShare,omitempty"`

	HeadlessSettingSources *string `json:"headlessSettingSources,omitempty"`
}

// AgentPatch mirrors AgentSettings' own `.partial()` shape.
type AgentPatch struct {
	appsettings.AgentPatch
	KeepAwakeWithAgents  *bool `json:"keepAwakeWithAgents,omitempty"`
	NotifyEnabled        *bool `json:"notifyEnabled,omitempty"`
	NotifyOnFinished     *bool `json:"notifyOnFinished,omitempty"`
	NotifyOnNeedsInput   *bool `json:"notifyOnNeedsInput,omitempty"`
	NotifyOnRunEnded     *bool `json:"notifyOnRunEnded,omitempty"`
	NotifyIncludeMessage *bool `json:"notifyIncludeMessage,omitempty"`
	UsageEnabled         *bool `json:"usageEnabled,omitempty"`
	StopGate             *bool `json:"stopGate,omitempty"`
	ConfirmTaskCreate    *bool `json:"confirmTaskCreate,omitempty"`
	RejectStaleDrafts    *bool `json:"rejectStaleDrafts,omitempty"`
	ReviewDetailsEdits   *bool `json:"reviewDetailsEdits,omitempty"`
	ReviewTaskWrites     *bool `json:"reviewTaskWrites,omitempty"`
	StepAgentsSpawn      *bool `json:"stepAgentsSpawn,omitempty"`
}

// MobilePatch mirrors MobileSettings' own `.partial()` shape.
type MobilePatch struct {
	Enabled    *bool `json:"enabled,omitempty"`
	Port       *int  `json:"port,omitempty"`
	AgentInput *bool `json:"agentInput,omitempty"`
}

// CapturePatch mirrors CaptureSettings' own `.partial()` shape.
type CapturePatch struct {
	Enabled *bool   `json:"enabled,omitempty"`
	Hotkey  *string `json:"hotkey,omitempty"`
}

// TrackingPatch is TrackingSettings with every field optional; each map replaces its whole leaf.
type TrackingPatch struct {
	ChangeRequest *map[string]bool `json:"changeRequest,omitempty"`
	Branch        *map[string]bool `json:"branch,omitempty"`
}

type SettingsPatch struct {
	Appearance *AppearancePatch `json:"appearance,omitempty"`
	Advanced   *AdvancedPatch   `json:"advanced,omitempty"`
	Git        *GitPatch        `json:"git,omitempty"`
	Ade        *AdePatch        `json:"ade,omitempty"`
	Mobile     *MobilePatch     `json:"mobile,omitempty"`
	Capture    *CapturePatch    `json:"capture,omitempty"`
	Agent      *AgentPatch      `json:"agent,omitempty"`
	Tracking   *TrackingPatch   `json:"tracking,omitempty"`
	Data       *DataPatch       `json:"data,omitempty"`
	Cache      *CachePatch      `json:"cache,omitempty"`
	Api        *ApiPatch        `json:"api,omitempty"`
	DbMcp      *DbMcpPatch      `json:"dbMcp,omitempty"`
}

// validateAppearanceSection mirrors upsertAppearance's own leaf list (repos/settings.go).
func validateAppearanceSection(a *AppearancePatch) error {
	if a == nil {
		return nil
	}
	if err := appsettings.ValidateAppearance(&a.AppearancePatch); err != nil {
		return err
	}
	if a.DateFormat != nil && !ValidDateFormat(*a.DateFormat) {
		return fmt.Errorf("model: appearance.dateFormat: invalid value %q", *a.DateFormat)
	}
	return nil
}

func validateAdvancedSection(a *AdvancedPatch) error {
	if a == nil {
		return nil
	}
	if a.GitLogLevel != nil && !appsettings.ValidLogLevel(*a.GitLogLevel) {
		return fmt.Errorf("model: advanced.gitLogLevel: invalid value %q", *a.GitLogLevel)
	}
	if a.OpLogRetentionDays != nil && !appsettings.InRange(1, 365)(*a.OpLogRetentionDays) {
		return fmt.Errorf("model: advanced.opLogRetentionDays: out of range value %d", *a.OpLogRetentionDays)
	}
	if a.ExpensiveQueryRows != nil && !appsettings.InRange(ExplainThresholdRowsMin, ExplainThresholdRowsMax)(*a.ExpensiveQueryRows) {
		return fmt.Errorf("model: advanced.expensiveQueryRows: out of range value %d", *a.ExpensiveQueryRows)
	}
	return nil
}

var (
	ValidFetchAutoIntervalMinutes = appsettings.InRange(0, 1440)
	// 0 is the "follow the app" sentinel, so the floor is 0, not the usual font-size minimum.
	ValidGraphFontSize = appsettings.InRange(0, 24)
)

// validateGitSection mirrors upsertGit's own leaf list (repos/settings.go).
func validateGitSection(g *GitPatch) error {
	if g == nil {
		return nil
	}
	if g.FetchAutoIntervalMinutes != nil && !ValidFetchAutoIntervalMinutes(*g.FetchAutoIntervalMinutes) {
		return fmt.Errorf("model: git.fetchAutoIntervalMinutes: out of range value %d", *g.FetchAutoIntervalMinutes)
	}
	if g.GraphFontSize != nil && !ValidGraphFontSize(*g.GraphFontSize) {
		return fmt.Errorf("model: git.graphFontSize: out of range value %d", *g.GraphFontSize)
	}
	return nil
}

// ValidAdeHeadlessSettingSources mirrors adeSettingsSchema.headlessSettingSources' enum.
func ValidAdeHeadlessSettingSources(v string) bool {
	return v == "user" || v == "all"
}

func floatInRange(lo, hi float64) func(float64) bool {
	return func(v float64) bool { return v >= lo && v <= hi }
}

var (
	ValidAdeHistoryDays  = appsettings.InRange(1, 365)
	ValidAdeWorkdayHours = floatInRange(1, 24)
	ValidAdeSpanDayShare = floatInRange(0.05, 1)
)

var adeISODateRe = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}$`)

// ValidAdeDateList reports at most 1000 ISO (YYYY-MM-DD) dates; offDays and workWeekendDays share
// it.
func ValidAdeDateList(vs []string) bool {
	if len(vs) > 1000 {
		return false
	}
	for _, v := range vs {
		if !adeISODateRe.MatchString(v) {
			return false
		}
	}
	return true
}

// validateAdeSection mirrors upsertAde's own leaf list (repos/settings.go).
func validateAdeSection(a *AdePatch) error {
	if a == nil {
		return nil
	}
	if a.HistoryDays != nil && !ValidAdeHistoryDays(*a.HistoryDays) {
		return fmt.Errorf("model: ade.historyDays: out of range value %d", *a.HistoryDays)
	}
	if a.OffDays != nil && !ValidAdeDateList(*a.OffDays) {
		return fmt.Errorf("model: ade.offDays: invalid date list")
	}
	if a.WorkWeekendDays != nil && !ValidAdeDateList(*a.WorkWeekendDays) {
		return fmt.Errorf("model: ade.workWeekendDays: invalid date list")
	}
	if a.WorkdayHours != nil && !ValidAdeWorkdayHours(*a.WorkdayHours) {
		return fmt.Errorf("model: ade.workdayHours: out of range value %v", *a.WorkdayHours)
	}
	if a.SpanDayShare != nil && !ValidAdeSpanDayShare(*a.SpanDayShare) {
		return fmt.Errorf("model: ade.spanDayShare: out of range value %v", *a.SpanDayShare)
	}
	if a.HeadlessSettingSources != nil && !ValidAdeHeadlessSettingSources(*a.HeadlessSettingSources) {
		return fmt.Errorf("model: ade.headlessSettingSources: invalid value %q", *a.HeadlessSettingSources)
	}
	return nil
}

// ValidMobilePort mirrors settingsDomain.ts's mobileSettingsSchema port bounds: unprivileged ports.
var ValidMobilePort = appsettings.InRange(1024, 65535)

func validateMobileSection(m *MobilePatch) error {
	if m == nil {
		return nil
	}
	if m.Port != nil && !ValidMobilePort(*m.Port) {
		return fmt.Errorf("model: mobile.port: out of range value %d", *m.Port)
	}
	return nil
}

func validateCaptureSection(c *CapturePatch) error {
	if c == nil || c.Hotkey == nil {
		return nil
	}
	if !ValidCaptureHotkey(*c.Hotkey) {
		return fmt.Errorf("model: capture.hotkey: invalid or reserved chord %q", *c.Hotkey)
	}
	return nil
}

func validateTrackingSection(t *TrackingPatch) error {
	if t == nil {
		return nil
	}
	for _, leaf := range []struct {
		kind string
		m    *map[string]bool
	}{{updates.KindChangeRequest, t.ChangeRequest}, {updates.KindBranch, t.Branch}} {
		if leaf.m == nil {
			continue
		}
		for id := range *leaf.m {
			if !updates.Known(leaf.kind, id) {
				return fmt.Errorf("model: tracking.%s: unknown concept %q", leaf.kind, id)
			}
		}
	}
	return nil
}

// Validate checks every patched leaf against the schema bounds, naming the offending leaf;
// fontFamily and fontSize are unbounded.
func (p SettingsPatch) Validate() error {
	if err := validateAppearanceSection(p.Appearance); err != nil {
		return err
	}
	if err := validateAdvancedSection(p.Advanced); err != nil {
		return err
	}
	if err := validateGitSection(p.Git); err != nil {
		return err
	}
	if err := validateAdeSection(p.Ade); err != nil {
		return err
	}
	if err := validateMobileSection(p.Mobile); err != nil {
		return err
	}
	if err := validateCaptureSection(p.Capture); err != nil {
		return err
	}
	if err := validateTrackingSection(p.Tracking); err != nil {
		return err
	}
	if err := validateDataSection(p.Data); err != nil {
		return err
	}
	if err := validateCacheSection(p.Cache); err != nil {
		return err
	}
	if err := validateApiSection(p.Api); err != nil {
		return err
	}
	if err := validateDbMcpSection(p.DbMcp); err != nil {
		return err
	}
	if p.Agent == nil {
		return nil
	}
	return appsettings.ValidateAgent(&p.Agent.AgentPatch)
}
