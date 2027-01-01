import { w } from "./language.svelte";
import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import type { Tone } from "./sample";

// These mirror `crates/connection/src/lib.rs`.
export type Home = "offline" | "vpn" | "direct" | "own" | "shared" | "behind" | "unsure";
export type Report = { home: Home; outside: string | null; router: string | null; gateway: string | null; ipv6: boolean; upnp: boolean };

export const HOMES: Record<Home, { name: string; tone: Tone; title: string; text: string }> = {
  shared: { name: w("Shared Address"), tone: "private", title: w("Use Tailscale"),
    text: w("Your internet provider shares one address between many homes (called CGNAT), so nothing can connect to yours directly. Tailscale works anyway and opens nothing on your router.") },
  behind: { name: w("No Own Address"), tone: "private", title: w("Use Tailscale"),
    text: w("Your router has no internet address of its own, so nothing can connect to your home directly. Usually the provider shares one address between many homes (called CGNAT). A second router or a VPN on your router looks the same. Tailscale works anyway and opens nothing on your router.") },
  own: { name: w("Own Address"), tone: "private", title: w("Tailscale Is Easiest, and WireGuard Is Possible"),
    text: w("Your home has its own internet address. Tailscale opens nothing on your router. WireGuard would need no outside company, but you'd have to open one port on your router.") },
  unsure: { name: w("Not Sure"), tone: "look", title: w("We Couldn't Tell, So Use Tailscale"),
    text: w("Your router didn't answer our question. That's common and nothing is wrong. Tailscale works on every kind of connection.") },
  direct: { name: w("No Router"), tone: "look", title: w("This Computer Is Directly on the Internet"),
    text: w("There is no router in between, so keep this computer's firewall on. AIDirectio opens nothing to the internet. Tailscale is the safest way in here too.") },
  vpn: { name: w("VPN Is On"), tone: "look", title: w("Turn Off Your VPN for the Check"),
    text: w("With a VPN, we'd see its address instead of your home's, so we asked nobody. You can turn it on again after the check.") },
  offline: { name: w("No Answer"), tone: "look", title: w("We Couldn't Check Your Connection"),
    text: w("This computer may be offline, or the outside server didn't answer. Check your internet connection and try again.") },
};

export type Backend = { check(): Promise<Report>; compare(outside: string, router: string): Promise<Home> };

const desktop: Backend = {
  check: () => invoke("check_connection"),
  compare: (outside, router) => invoke("compare_addresses", { outside, router }),
};

/** Made-up answers for the design preview. The addresses are from ranges set aside for examples. */
export const sample = (home: Home = "shared"): Backend => ({
  check: async () => ({ home, outside: "203.0.113.7", router: home === "shared" ? "100.64.3.2" : null, gateway: "192.168.1.1", ipv6: false, upnp: true }),
  compare: async (outside, router) => (outside === router ? "own" : "behind"),
});

export const backend: Backend = real ? desktop : sample();
