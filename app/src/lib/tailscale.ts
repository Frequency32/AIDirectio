import { w } from "./language.svelte";
import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";

// These mirror `app/src-tauri/src/tailscale.rs`.
export type Stage = "missing" | "off" | "signed-out" | "waiting" | "approval" | "starting" | "paused" | "connected";
export type Safety = "quantum-safe" | "ordinary" | "unknown";
export type Device = { name: string; system: string; online: boolean; safety: Safety };
export type State = { stage: Stage; version: string | null; outdated: boolean; ours: boolean; closed: boolean | null; account: string | null; devices: Device[]; name: string | null; certificates: boolean; /** Allowed devices can reach AIDirectio. */ open: boolean };

export type Backend = {
  look(): Promise<State>;
  /** Installs it if it's missing, and asks for a page to sign in. */
  setUp(): Promise<void>;
  openSignIn(): Promise<boolean>;
  /** Tailscale's own page for looking after the whole network. */
  openConsole(): Promise<boolean>;
  remove(): Promise<void>;
};

const desktop: Backend = {
  look: () => invoke("tailscale"),
  setUp: () => invoke("set_up_tailscale"),
  openSignIn: () => invoke("open_tailscale_sign_in"),
  openConsole: () => invoke("open_tailscale_console"),
  remove: () => invoke("remove_tailscale"),
};

export const SAFETY: Record<Safety, string> = {
  "quantum-safe": w("Quantum-safe connection"),
  ordinary: w("Ordinary encryption: update Tailscale on this device"),
  unknown: w("No connection yet"),
};

/** Made-up states for the design preview and the tests. */
export function sample(stage: Stage = "missing"): Backend {
  const state = (): State => ({ stage, version: stage === "missing" ? null : "1.106.6", outdated: false, ours: true, closed: true, name: "home", certificates: false, open: false,
    account: stage === "connected" ? "you@example.com" : null,
    devices: stage === "connected" ? [{ name: "my-phone", system: "android", online: true, safety: "quantum-safe" }] : [] });
  return {
    look: async () => state(),
    setUp: async () => { stage = "waiting"; },
    openSignIn: async () => { stage = "connected"; return true; },
    openConsole: async () => true,
    remove: async () => { stage = "missing"; },
  };
}

export const backend: Backend = real ? desktop : sample();
