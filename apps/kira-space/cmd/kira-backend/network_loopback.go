//go:build loopbacklan

// The integration tests' build: the phone server takes loopback for the trusted LAN, so it can be
// served on a machine that has no private network. No packaging script sets this tag.
package main

import (
	"net/netip"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/lannet"
)

func overrideNetwork(options *appwire.Options) {
	addr := netip.MustParsePrefix("127.0.0.1/8")
	network := lannet.Network{
		Interface: "lo", Addr: addr,
		Identity: lannet.Identity{
			Subnet: addr.Masked(), RouterIP: netip.MustParseAddr("127.0.0.254"), RouterMAC: "02:00:00:00:00:01",
		},
	}
	options.MobileIsLAN = netip.Addr.IsLoopback
	options.MobileDetect = func() (lannet.Network, error) { return network, nil }
	options.MobileFind = func(id lannet.Identity) (lannet.Network, error) {
		if id != network.Identity {
			return lannet.Network{}, lannet.ErrAway
		}
		return network, nil
	}
}
