// Package docker is the test copy of the wire types of internal/docker.
package docker

type StatusArgs struct {
	Refresh bool `json:"refresh"`
}

type UseContextArgs struct {
	Name string `json:"name"`
}

type ListArgs struct {
	All bool `json:"all"`
}

type IDArgs struct {
	ID string `json:"id"`
}

type InspectArgs struct {
	Kind string `json:"kind"`
	ID   string `json:"id"`
}

type WindowArgs struct {
	WindowKey string `json:"windowKey"`
}

type StatsArgs struct {
	WindowKey string   `json:"windowKey"`
	IDs       []string `json:"ids"`
}

type StreamArgs struct {
	StreamID string `json:"streamId"`
}

type ExecWriteArgs struct {
	TerminalID string `json:"terminalId"`
	Data       string `json:"data"`
}

type ExecResizeArgs struct {
	TerminalID string `json:"terminalId"`
	Cols       int    `json:"cols"`
	Rows       int    `json:"rows"`
}

type ExecCloseArgs struct {
	TerminalID string `json:"terminalId"`
}

type DiskCategory struct {
	Count       int64 `json:"count"`
	Active      int64 `json:"active"`
	Size        int64 `json:"size"`
	Reclaimable int64 `json:"reclaimable"`
}

type VolumeDisk struct {
	Name     string `json:"name"`
	Size     int64  `json:"size"`
	RefCount int64  `json:"refCount"`
}

type DiskUsage struct {
	TakenAt     string       `json:"takenAt"`
	DurationMs  int64        `json:"durationMs"`
	Total       int64        `json:"total"`
	Images      DiskCategory `json:"images"`
	Containers  DiskCategory `json:"containers"`
	Volumes     DiskCategory `json:"volumes"`
	BuildCache  DiskCategory `json:"buildCache"`
	VolumeSizes []VolumeDisk `json:"volumeSizes"`
}

type ContainerSize struct {
	SizeRw     int64  `json:"sizeRw"`
	SizeRootFs int64  `json:"sizeRootFs"`
	TakenAt    string `json:"takenAt"`
	DurationMs int64  `json:"durationMs"`
}

type Resources struct {
	CPUShares         int64  `json:"cpuShares"`
	NanoCPUs          int64  `json:"nanoCpus"`
	CPUQuota          int64  `json:"cpuQuota"`
	CPUPeriod         int64  `json:"cpuPeriod"`
	CpusetCpus        string `json:"cpusetCpus"`
	CpusetMems        string `json:"cpusetMems"`
	Memory            int64  `json:"memory"`
	MemorySwap        int64  `json:"memorySwap"`
	MemoryReservation int64  `json:"memoryReservation"`
	BlkioWeight       int    `json:"blkioWeight"`
	PidsLimit         int64  `json:"pidsLimit"`
}

type RestartPolicy struct {
	Name       string `json:"name"`
	MaxRetries int    `json:"maxRetries"`
}

type EditNetwork struct {
	Name    string   `json:"name"`
	Aliases []string `json:"aliases"`
	IPv4    string   `json:"ipv4"`
	IPv6    string   `json:"ipv6"`
}

type InPlaceSpec struct {
	Name      string        `json:"name"`
	Resources Resources     `json:"resources"`
	Restart   RestartPolicy `json:"restart"`
	Networks  []EditNetwork `json:"networks"`
}

type PortBinding struct {
	ContainerPort int    `json:"containerPort"`
	Proto         string `json:"proto"`
	HostIP        string `json:"hostIp"`
	HostPort      string `json:"hostPort"`
}

type EditMount struct {
	Key      string `json:"key"`
	Type     string `json:"type"`
	Source   string `json:"source"`
	Target   string `json:"target"`
	ReadOnly bool   `json:"readOnly"`
}

type RecreateSpec struct {
	Image      string            `json:"image"`
	Cmd        []string          `json:"cmd"`
	Entrypoint []string          `json:"entrypoint"`
	Env        []string          `json:"env"`
	Labels     map[string]string `json:"labels"`
	User       string            `json:"user"`
	Hostname   string            `json:"hostname"`
	Ports      []PortBinding     `json:"ports"`
	Mounts     []EditMount       `json:"mounts"`
	CapAdd     []string          `json:"capAdd"`
	CapDrop    []string          `json:"capDrop"`
}

type AnonVolume struct {
	Name        string `json:"name"`
	Destination string `json:"destination"`
}

type EditSpec struct {
	ID               string       `json:"id"`
	State            string       `json:"state"`
	BaseHash         string       `json:"baseHash"`
	InPlace          InPlaceSpec  `json:"inPlace"`
	Recreate         RecreateSpec `json:"recreate"`
	NetworkMode      string       `json:"networkMode"`
	Managed          string       `json:"managed"`
	AutoRemove       bool         `json:"autoRemove"`
	Origin           string       `json:"origin"`
	OriginName       string       `json:"originName"`
	AnonymousVolumes []AnonVolume `json:"anonymousVolumes"`
	Dependents       []string     `json:"dependents"`
	Preserved        []string     `json:"preserved"`
}

type UpdateArgs struct {
	ID       string      `json:"id"`
	BaseHash string      `json:"baseHash"`
	Spec     InPlaceSpec `json:"spec"`
}

type UpdateResult struct {
	Applied  []string `json:"applied"`
	Warnings []string `json:"warnings"`
}

type RecreateArgs struct {
	ID       string       `json:"id"`
	BaseHash string       `json:"baseHash"`
	InPlace  InPlaceSpec  `json:"inPlace"`
	Recreate RecreateSpec `json:"recreate"`
}

type RecreateResult struct {
	ID       string   `json:"id"`
	Name     string   `json:"name"`
	OldID    string   `json:"oldId"`
	Warnings []string `json:"warnings"`
}

type Endpoint struct {
	Context string `json:"context"`
	Host    string `json:"host"`
	Source  string `json:"source"`
	Secure  bool   `json:"secure"`
	Remote  bool   `json:"remote"`
}

type ContextInfo struct {
	Name        string `json:"name"`
	Host        string `json:"host"`
	Description string `json:"description"`
	Current     bool   `json:"current"`
}

type ChangedEvent struct {
	Kinds []string `json:"kinds"`
}

type ExecOpenArgs struct {
	WindowKey   string `json:"windowKey"`
	TerminalID  string `json:"terminalId"`
	ContainerID string `json:"containerId"`
	Cols        int    `json:"cols"`
	Rows        int    `json:"rows"`
}

type ExecOpenResult struct {
	Shell string `json:"shell"`
}

type LogLine struct {
	Stream string `json:"stream"`
	TS     string `json:"ts,omitempty"`
	Text   string `json:"text"`
}

type LogsEvent struct {
	StreamID string    `json:"streamId"`
	Lines    []LogLine `json:"lines"`
	Ended    bool      `json:"ended"`
	Error    string    `json:"error,omitempty"`
}

type LogsOpenArgs struct {
	WindowKey   string `json:"windowKey"`
	StreamID    string `json:"streamId"`
	ContainerID string `json:"containerId"`
	Tail        int    `json:"tail"`
	Timestamps  bool   `json:"timestamps"`
	Follow      bool   `json:"follow"`
}

type EngineInfo struct {
	Version         string `json:"version"`
	APIVersion      string `json:"apiVersion"`
	OS              string `json:"os"`
	Arch            string `json:"arch"`
	OperatingSystem string `json:"operatingSystem"`
	KernelVersion   string `json:"kernelVersion"`
	CPUs            int    `json:"cpus"`
	MemTotal        int64  `json:"memTotal"`
	Containers      int    `json:"containers"`
	Running         int    `json:"running"`
	Paused          int    `json:"paused"`
	Stopped         int    `json:"stopped"`
	Images          int    `json:"images"`
}

type Status struct {
	State    string      `json:"state"`
	Reason   string      `json:"reason,omitempty"`
	Message  string      `json:"message,omitempty"`
	Endpoint Endpoint    `json:"endpoint"`
	Engine   *EngineInfo `json:"engine,omitempty"`
}

type Port struct {
	IP          string `json:"ip"`
	PrivatePort int    `json:"privatePort"`
	PublicPort  int    `json:"publicPort"`
	Type        string `json:"type"`
}

type Container struct {
	ID             string   `json:"id"`
	Name           string   `json:"name"`
	Image          string   `json:"image"`
	ImageID        string   `json:"imageId"`
	State          string   `json:"state"`
	Status         string   `json:"status"`
	Created        int64    `json:"created"`
	Ports          []Port   `json:"ports"`
	ComposeProject string   `json:"composeProject"`
	ComposeService string   `json:"composeService"`
	Origin         string   `json:"origin"`
	OriginName     string   `json:"originName"`
	Networks       []string `json:"networks"`
}

type Image struct {
	ID         string   `json:"id"`
	Tags       []string `json:"tags"`
	Size       int64    `json:"size"`
	Created    int64    `json:"created"`
	Containers int      `json:"containers"`
	Dangling   bool     `json:"dangling"`
}

type Volume struct {
	Name       string            `json:"name"`
	Driver     string            `json:"driver"`
	Mountpoint string            `json:"mountpoint"`
	Scope      string            `json:"scope"`
	Created    string            `json:"created"`
	Labels     map[string]string `json:"labels"`
	UsedBy     []string          `json:"usedBy"`
}

type Network struct {
	ID         string   `json:"id"`
	Name       string   `json:"name"`
	Driver     string   `json:"driver"`
	Scope      string   `json:"scope"`
	Internal   bool     `json:"internal"`
	Subnets    []string `json:"subnets"`
	Containers int      `json:"containers"`
	Builtin    bool     `json:"builtin"`
	UsedBy     []string `json:"usedBy"`
}

type Mount struct {
	Type        string `json:"type"`
	Name        string `json:"name"`
	Source      string `json:"source"`
	Destination string `json:"destination"`
	Mode        string `json:"mode"`
	RW          bool   `json:"rw"`
}

type NetworkAttachment struct {
	Network    string   `json:"network"`
	IPAddress  string   `json:"ipAddress"`
	Gateway    string   `json:"gateway"`
	MacAddress string   `json:"macAddress"`
	Aliases    []string `json:"aliases"`
}

type ContainerDetail struct {
	Container          Container           `json:"container"`
	Command            []string            `json:"command"`
	Entrypoint         []string            `json:"entrypoint"`
	Env                []string            `json:"env"`
	WorkingDir         string              `json:"workingDir"`
	User               string              `json:"user"`
	RestartPolicy      string              `json:"restartPolicy"`
	Health             string              `json:"health"`
	StartedAt          string              `json:"startedAt"`
	FinishedAt         string              `json:"finishedAt"`
	ExitCode           int                 `json:"exitCode"`
	TTY                bool                `json:"tty"`
	Mounts             []Mount             `json:"mounts"`
	Labels             map[string]string   `json:"labels"`
	NetworkAttachments []NetworkAttachment `json:"networkAttachments"`
	Raw                string              `json:"raw"`
}

type InspectResult struct {
	Raw string `json:"raw"`
}

type RestoreState struct {
	State      string        `json:"state"`
	EngineID   string        `json:"engineId"`
	Context    string        `json:"context"`
	DetectedAt int64         `json:"detectedAt"`
	BootAt     int64         `json:"bootAt"`
	Items      []RestoreItem `json:"items"`
}

type RestoreItem struct {
	ID             string `json:"id"`
	Name           string `json:"name"`
	Image          string `json:"image"`
	ComposeProject string `json:"composeProject"`
	ComposeService string `json:"composeService"`
	Status         string `json:"status"`
	Error          string `json:"error,omitempty"`
}

type RestoreArgs struct {
	EngineID string   `json:"engineId"`
	IDs      []string `json:"ids"`
}

type RestoreDismissArgs struct {
	EngineID string `json:"engineId"`
}

type RestoreResultItem struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	OK    bool   `json:"ok"`
	Error string `json:"error"`
}

type RestoreResult struct {
	Items []RestoreResultItem `json:"items"`
}

type StatsSample struct {
	ID         string  `json:"id"`
	CPUPercent float64 `json:"cpuPercent"`
	MemUsage   uint64  `json:"memUsage"`
	MemLimit   uint64  `json:"memLimit"`
	MemPercent float64 `json:"memPercent"`
	NetRx      uint64  `json:"netRx"`
	NetTx      uint64  `json:"netTx"`
	BlockRead  uint64  `json:"blockRead"`
	BlockWrite uint64  `json:"blockWrite"`
	Pids       uint64  `json:"pids"`
	At         int64   `json:"at"`
}

type StatsEvent struct {
	Samples []StatsSample `json:"samples"`
}

const ChannelChanged = "kira:docker:changed"
const ChannelStatus = "kira:docker:status"
const ChannelStats = "kira:docker:stats"
const ChannelLogs = "kira:docker:logs"
const ChannelExec = "kira:docker:exec"
const ChannelRestore = "kira:docker:restore"
