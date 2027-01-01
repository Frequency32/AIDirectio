import { many, t } from "./language.svelte";
import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import { sample as sampleTailscale, backend as tailscale, type State as Network } from "./tailscale";

// These mirror `crates/gateway/src/phones.rs` and `app/src-tauri/src/devices.rs`. Times are in seconds since 1970.
export type Known = { id: string; name: string; added: number; seen: number; chats: boolean; incognito: boolean };
export type Stage = { stage: "none" } | { stage: "shown"; seconds: number } | { stage: "asked"; name: string; number: string } | { stage: "allowed" };
/** The dark squares of a QR code as an SVG path. This one leads to the page for devices, and adds nobody. */
export type WebPage = { path: string; side: number; address: string };
/** This one adds a device. Without a camera, `typed` is entered at `address`. */
export type Code = WebPage & { typed: string };

export type Backend = {
  network(): Promise<Network>;
  /** AIDirectio's own parts are installed, and from this version. */
  ready(): Promise<boolean>;
  devices(): Promise<Known[]>;
  openCertificates(): Promise<boolean>;
  open(name: string): Promise<void>;
  /** Whether the page answers, with a certificate that browsers accept. */
  check(): Promise<boolean>;
  close(): Promise<void>;
  webPage(): Promise<WebPage>;
  openWebPage(): Promise<boolean>;
  begin(): Promise<Code>;
  stage(): Promise<Stage>;
  allow(number: string): Promise<void>;
  cancel(): Promise<void>;
  remove(id: string): Promise<void>;
  /** Whether the device may see, change and delete the saved chats. */
  share(id: string, yes: boolean): Promise<void>;
  /** Whether a device that may see the saved chats may also chat without saving. */
  incognito(id: string, yes: boolean): Promise<void>;
};

const desktop: Backend = {
  network: tailscale.look,
  ready: async () => (await invoke("ollama_version")) !== null && !(await invoke("ollama_outdated")),
  devices: () => invoke("devices"),
  openCertificates: () => invoke("open_tailscale_certificates"),
  open: (name) => invoke("open_door", { name }),
  check: () => invoke("check_door"),
  close: () => invoke("close_door"),
  webPage: () => invoke("web_page"),
  openWebPage: () => invoke("open_web_page"),
  begin: () => invoke("begin_pairing"),
  stage: () => invoke("pairing"),
  allow: (number) => invoke("allow_device", { number }),
  cancel: () => invoke("cancel_pairing"),
  remove: (id) => invoke("remove_device", { id }),
  share: (id, yes) => invoke("share_chats", { id, yes }),
  incognito: (id, yes) => invoke("allow_incognito", { id, yes }),
};

/** Why a name can't be used, or nothing. The helper checks it again. */
export function wrongName(name: string): string | undefined {
  if (/^(?!-)[a-z0-9-]{1,30}(?<!-)$/.test(name)) return undefined;
  return t("Use 1 to 30 small letters, digits or hyphens, with no hyphen at the start or end.");
}

export function when(seconds: number, now = Date.now() / 1000): string {
  const days = Math.floor((now - seconds) / 86400);
  if (days < 1) return now - seconds < 3600 ? t("in the last hour") : t("in the last 24 hours");
  return days === 1 ? t("yesterday") : many(days, "{count} day ago", "{count} days ago");
}

/** Made-up devices for the design preview and the tests. */
export function sample(start: { open?: boolean; certificates?: boolean } = {}): Backend {
  let { open = true, certificates = true } = start;
  const now = Date.now() / 1000;
  let known: Known[] = [{ id: "a1", name: "Android Phone", added: now - 18 * 86400, seen: now - 60, chats: true, incognito: true }, { id: "b2", name: "Android Tablet", added: now - 200 * 86400, seen: now - 94 * 86400, chats: false, incognito: true }];
  let stage: Stage = { stage: "none" };
  let asks = 0;
  return {
    network: async () => ({ ...(await sampleTailscale("connected").look()), open, certificates }),
    ready: async () => true,
    devices: async () => known,
    openCertificates: async () => { certificates = true; return true; },
    open: async () => { open = true; },
    check: async () => true,
    close: async () => { open = false; },
    webPage: async () => ({ address: "https://home.example.ts.net", path: "M0 0h7v7h-7zM14 0h7v7h-7zM0 14h7v7h-7zM9 9h3v3h-3z", side: 21 }),
    openWebPage: async () => true,
    begin: async () => { asks = 0; stage = { stage: "shown", seconds: 300 }; return { address: "https://home.example.ts.net", typed: "0123456789ABCDEFGHJKMNPQRSTV", path: "M0 0h7v7h-7zM14 0h7v7h-7zM0 14h7v7h-7zM9 9h3v3h-3z", side: 21 }; },
    stage: async () => { if (stage.stage === "shown" && ++asks > 2) stage = { stage: "asked", name: "Android Phone", number: "418302" }; return stage; },
    allow: async () => { known = [...known, { id: "c3", name: "Android Phone", added: now, seen: now, chats: false, incognito: true }]; stage = { stage: "allowed" }; },
    cancel: async () => { stage = { stage: "none" }; },
    remove: async (id) => { known = known.filter((one) => one.id !== id); },
    share: async (id, yes) => { known = known.map((one) => (one.id === id ? { ...one, chats: yes } : one)); },
    incognito: async (id, yes) => { known = known.map((one) => (one.id === id ? { ...one, incognito: yes } : one)); },
  };
}

export const backend: Backend = real ? desktop : sample();
