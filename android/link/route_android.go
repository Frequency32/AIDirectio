package link

import "tailscale.com/net/netmon"

func updateRoute(name string) { netmon.UpdateLastKnownDefaultRouteInterface(name) }
