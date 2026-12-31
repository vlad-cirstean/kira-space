package standin

import (
	"io/fs"
	"net/netip"
	"testing/fstest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/lannet"
)

// UseLoopback makes the phone server take loopback for the trusted LAN, so it can be served on a
// machine that has no private network.
func UseLoopback(o *appwire.Options) {
	addr := netip.MustParsePrefix("127.0.0.1/8")
	network := lannet.Network{
		Interface: "lo", Addr: addr,
		Identity: lannet.Identity{
			Subnet: addr.Masked(), RouterIP: netip.MustParseAddr("127.0.0.254"), RouterMAC: "02:00:00:00:00:01",
		},
	}
	o.MobileIsLAN = netip.Addr.IsLoopback
	o.MobileDetect = func() (lannet.Network, error) { return network, nil }
	o.MobileFind = func(id lannet.Identity) (lannet.Network, error) {
		if id != network.Identity {
			return lannet.Network{}, lannet.ErrAway
		}
		return network, nil
	}
}

// PhoneAssets is the stub page the phone server serves instead of the built one.
func PhoneAssets() fs.FS {
	return fstest.MapFS{"index.html": {Data: []byte("<!doctype html><title>phone</title>")}}
}
