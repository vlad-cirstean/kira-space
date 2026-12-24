package wirerecord

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/appstorage"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

func methodArgs(method string) key   { return key{serviceFile(method), method, dirArgs} }
func methodResult(method string) key { return key{serviceFile(method), method, dirResult} }
func hostArgs(method string) key     { return key{hostFile, method, dirArgs} }
func hostResult(method string) key   { return key{hostFile, method, dirResult} }

// samples stands in for the messages no flow test produces. Host calls all do: flows fake the shell
// behind its Go interfaces, so nothing crosses as a message.
var samples = map[key]any{
	methodArgs("ApiConfigService.DeleteSecret"): []any{bridge.ApiSecretNameArgs{Name: "apiKey", Owner: "api"}},
	methodResult("ApiConfigService.DeleteSecret"): bridge.ApiConfigView{
		Dir: "<space>/api", EnvironmentsDir: "<space>/environments",
		Files: []bridge.ApiConfigFile{{
			File: "shop.json", Kind: "collection", Path: "<space>/api/shop.json", Name: "Shop",
			Problem: &configfs.ViewProblem{Line: 3, Message: "unexpected end of JSON input"}, LastGood: true,
			Skipped: []apifiles.SkippedView{},
		}},
		Secrets: []bridge.ApiConfigSecret{{Owner: "api", Name: "apiKey", Set: true, Referenced: true}},
		Storage: secrets.Status{Available: true, Backend: "keychain"},
	},
	methodArgs("ResponseHistoryService.Delete"): []any{bridge.ResponseHistoryIDArgs{ID: "<id:1>"}},
	methodResult("TreeService.KeyTypes"):        []string{"string", "hash"},
	methodResult("UpdateService.Check"): bridge.UpdateStatus{
		UpdateAvailable: true, CurrentVersion: "0.4.5", TargetVersion: "0.4.6", NewestVersion: "0.4.6",
		InstallLogPath: "<space>/logs/update.log",
	},
	methodResult("DockerService.DiskUsage"): docker.DiskUsage{
		TakenAt: "<time>", DurationMs: 1, Total: 4096,
		Images:      docker.DiskCategory{Count: 2, Active: 1, Size: 2048, Reclaimable: 1024},
		Containers:  docker.DiskCategory{Count: 1, Active: 1, Size: 1024, Reclaimable: 512},
		Volumes:     docker.DiskCategory{Count: 1, Active: 1, Size: 512, Reclaimable: 256},
		BuildCache:  docker.DiskCategory{Count: 1, Active: 1, Size: 512, Reclaimable: 512},
		VolumeSizes: []docker.VolumeDisk{{Name: "data", Size: 512, RefCount: 1}},
	},
	methodArgs("DockerService.RecreateContainer"): []any{docker.RecreateArgs{
		ID: "c1", BaseHash: "h1",
		InPlace: docker.InPlaceSpec{
			Name: "web", Resources: docker.Resources{Memory: 268435456},
			Restart:  docker.RestartPolicy{Name: "on-failure", MaxRetries: 3},
			Networks: []docker.EditNetwork{{Name: "bridge", Aliases: []string{"web"}, IPv4: "172.18.0.2", IPv6: "fd00::2"}},
		},
		Recreate: docker.RecreateSpec{
			Image: "nginx:alpine", Cmd: []string{"nginx"}, Entrypoint: []string{"/entry.sh"}, Env: []string{"MODE=test"},
			Labels: map[string]string{"app": "web"}, User: "nginx", Hostname: "web",
			Ports:  []docker.PortBinding{{ContainerPort: 80, Proto: "tcp", HostIP: "127.0.0.1", HostPort: "8080"}},
			Mounts: []docker.EditMount{{Key: "m1", Type: "volume", Source: "data", Target: "/data", ReadOnly: true}},
			CapAdd: []string{"NET_ADMIN"}, CapDrop: []string{"MKNOD"},
		},
	}},
	methodResult("DockerService.RecreateContainer"): docker.RecreateResult{
		ID: "c2", Name: "web", OldID: "c1", Warnings: []string{"memory limit without swap limit"},
	},
	{eventsFile, "kira:git:autoFetch.changed", dirPayload}: gitsession.AutoFetchEvent{
		RepoID: "<id:1>", AutoFetch: &gitpreflight.AutoFetchStatus{State: "error", Kind: "network", Message: "fetch failed", At: "<time>"},
	},
	hostArgs(hostcall.DialogSaveFile):        hostcall.SaveFileArgs{Directory: "<tmp>/out", Filename: "export.csv"},
	hostResult(hostcall.DialogSaveFile):      hostcall.PathResult{Path: "<tmp>/out/export.csv"},
	hostArgs(hostcall.DialogOpenFile):        hostcall.OpenFileArgs{Title: "Open", FilterName: "JSON", FilterPattern: "*.json"},
	hostResult(hostcall.DialogOpenFile):      hostcall.PathResult{Path: "<tmp>/in.json"},
	hostArgs(hostcall.DialogOpenFiles):       hostcall.OpenFileArgs{Title: "Attach", FilterName: "Images", FilterPattern: "*.png"},
	hostResult(hostcall.DialogOpenFiles):     hostcall.PathsResult{Paths: []string{"<tmp>/a.png", "<tmp>/b.png"}},
	hostArgs(hostcall.DialogOpenDirectory):   hostcall.OpenDirectoryArgs{Title: "Choose a folder"},
	hostResult(hostcall.DialogOpenDirectory): hostcall.PathResult{Path: "<tmp>/repo"},
	hostResult(hostcall.ClipboardText):       hostcall.ClipboardTextResult{Text: "copied text", OK: true},
	hostArgs(hostcall.ClipboardSetImage):     hostcall.SetImageArgs{Paths: []string{"<tmp>/a.png"}},
	hostArgs(hostcall.BrowserOpenURL):        hostcall.URLArgs{URL: "https://example.com/pr/1"},
	hostArgs(hostcall.FileOpen):              hostcall.PathArgs{Path: "<tmp>/repo/README.md"},
	hostArgs(hostcall.FileReveal):            hostcall.PathArgs{Path: "<tmp>/repo/README.md"},
	hostArgs(hostcall.WindowOpen): hostcall.WindowOpenArgs{Kind: hostcall.WindowTorn, Record: appstorage.WindowRecord{
		Key: "w2", Order: 1, Bounds: &appstorage.WindowBounds{X: 10, Y: 20, Width: 800, Height: 600},
	}},
	hostArgs(hostcall.WindowClose):        hostcall.WindowKeyArgs{Key: "w2"},
	hostResult(hostcall.WindowClose):      hostcall.WindowResult{Found: true},
	hostArgs(hostcall.WindowRaise):        hostcall.WindowKeyArgs{Key: "w2"},
	hostResult(hostcall.WindowRaise):      hostcall.WindowResult{Found: true},
	hostArgs(hostcall.WindowSetTitle):     hostcall.WindowTitleArgs{Key: "w2", Title: "Kira Space"},
	hostResult(hostcall.WindowSetTitle):   hostcall.WindowResult{Found: true},
	hostArgs(hostcall.ShortcutRegister):   hostcall.ShortcutArgs{Accelerator: "CmdOrCtrl+Shift+K"},
	hostArgs(hostcall.ShortcutUnregister): hostcall.ShortcutArgs{Accelerator: "CmdOrCtrl+Shift+K"},
	hostArgs(hostcall.NotifyShow): hostcall.Notification{
		ID: "n1", Title: "Task finished", Body: "Review is ready", Thread: "tasks", Data: map[string]string{"taskId": "t1"},
	},
	hostArgs(hostcall.NotifyClear): hostcall.NotifyClearArgs{ID: "n1"},
	{hostFile, "hostcall.WindowState", dirToGo}: hostcall.WindowState{
		Event: hostcall.WindowShortcut, Key: "w2",
		Bounds: &appstorage.WindowBounds{X: 10, Y: 20, Width: 800, Height: 600}, Accelerator: "CmdOrCtrl+Shift+K",
	},
	{hostFile, "hostcall.CloseAnswer", dirToGo}: hostcall.CloseAnswer{Action: hostcall.CloseHide},
	{hostFile, "hostcall.OsEvent", dirToGo}: hostcall.OsEvent{
		Event: hostcall.OsFilesOpened, ID: "n1", Paths: []string{"/work/notes.txt"},
	},
}
