//go:build !android

package link

// Everywhere else, Tailscale finds the way by itself.
func updateRoute(string) {}
