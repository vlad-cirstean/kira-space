package flowharness

// WithHosts puts a second local runner behind the Docker hosts, so a host task runs without an
// engine: the "container" of every host is that runner, its work volume a temp folder (HostWork).
// It implies WithRunner, since the desktop's own runner stays.
func WithHosts() Opt {
	return func(o *options) { o.runner, o.hosts = true, true }
}

// HostWork is the work volume of the stand-in host; "" without WithHosts.
func (a *App) HostWork() string {
	if a.hostStandIn == nil {
		return ""
	}
	return a.hostStandIn.Work()
}

// CutHostLink drops the link to the stand-in host and refuses every dial until HealHostLink: the
// host goes reconnecting, then offline. The runner and its sessions keep running, as a container
// does behind a lost network.
func (a *App) CutHostLink() { a.hostStandIn.CutLink(true) }

// HealHostLink lets the client dial the stand-in host again.
func (a *App) HealHostLink() { a.hostStandIn.CutLink(false) }

// FailHostStart makes every start of the stand-in host fail with msg after its container runs, as
// an image that fails the host check does: the host lands in error with the container left
// running. "" makes starts work again.
func (a *App) FailHostStart(msg string) { a.hostStandIn.FailStart(msg) }

// HostContainerRunning reports whether the stand-in container runs.
func (a *App) HostContainerRunning() bool { return a.hostStandIn.Running() }
