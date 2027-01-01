import { list, many, num, say, t } from "./language.svelte";
import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import { sample as sampleDevices, type Known } from "./devices";
import { backend as engines, ENGINES, sample as sampleEngines, type Engine } from "./engines";
import { explainProblem } from "./ollama";
import type { Tone } from "./sample";
import type { News } from "./updates.svelte";
import { backend as tailscale, sample as sampleTailscale, type State as Network } from "./tailscale";

/** Mirrors `app/src-tauri/src/security.rs`. `null`: the system gave no answer. */
export type Closed = { services: boolean | null; only_owner: boolean | null; other_ollama: boolean | null };
/** `null` or `{ problem }`: this couldn't be found out, which is never called safe. */
export type Facts = {
  closed: Closed | null;
  engines: Engine[] | null;
  network: Network | null;
  devices: Known[] | null;
  chats: { unreadable: number } | { problem: unknown };
};
export type Finding = { tone: Tone; title: string; text: string; link?: [name: string, address: string] };

/** Days without use after which a device is worth a look. */
export const LONG = 60;

/** What the facts mean, the most important first. Updates have their own message; `news` is what is known about new versions. */
export function judge({ closed, engines, network, devices, chats }: Facts, news: News["state"] = "nothing", now = Date.now() / 1000): Finding[] {
  const found: Finding[] = [];
  const unknown: string[] = [];
  const add = (tone: Tone, title: string, text: string, link?: Finding["link"]) => found.push({ tone, title, text, link });
  const installed = engines?.filter((one) => one.version) ?? [];

  if (!engines) unknown.push(t("which engines are installed"));
  else if (!installed.length) add("look", t("Ollama Isn't Installed"), t("It's the program that runs your AI. Until then, there is little to check."), [t("Install Ollama"), "#/models"]);

  if (!engines || installed.length) {
    if (!closed || closed.services === null) unknown.push(t("whether your engines are closed off"));
    else if (closed.services) add("private", t("Your Engines Are Closed Off"), t("They have no internet and no home network, and they can't see your home folder."));
    else add("exposed", t("An Engine Isn't Closed Off"), t("The system settings of one of AIDirectio's services were changed, so it may reach your network or your files. That takes admin rights. If it was you, undo it. If not, find out who did."));
    if (!closed || closed.only_owner === null) unknown.push(t("who on this computer can use AIDirectio"));
    else if (closed.only_owner) add("private", t("Other Accounts Can't Use It"), t("Only your account on this computer can use AIDirectio."));
    else add("exposed", t("Another Account May Use AIDirectio"), t("The way into AIDirectio belongs to another account on this computer, or is open to more than one."));

    if (!devices) unknown.push(t("which devices have access"));
    if (!network) unknown.push(t("whether Tailscale lets devices in"));
    else if (network.open) add("private", t("Only Your Devices Can Get In"), say(t("They come through your private Tailscale network and need your permission."), devices && many(devices.length, "{count} device has it.", "{count} devices have it."), t("AIDirectio opens nothing on your router.")));
    else if (network.ours && network.closed === false) add("look", t("Your Tailscale Devices Can Connect to This Computer"), t("AIDirectio itself is closed to them, but other programs on this computer may not be. Another program changed this setting of Tailscale."), [t("Open Away from Home"), "#/away"]);
    else add("private", t("No Other Device Can Get In"), t("AIDirectio works only on this computer, and it opens nothing on your router."));
    for (const one of devices ?? []) {
      const days = Math.floor((now - one.seen) / 86400);
      if (days >= LONG) add("look", t("{name} Hasn't Been Used for {days} Days", { name: one.name, days: num(days) }), t("If it's lost or given away, remove its access."), [t("Review Devices"), "#/devices"]);
    }
  }
  if (network?.outdated && network.version) add("look", t("Tailscale Needs an Update"), t("You have version {version}. Quantum-safe connections need 1.106.5 or newer. Install your system's updates.", { version: network.version }));
  for (const one of network?.open ? network.devices : [])
    if (one.safety === "ordinary") add("look", t("The Connection to {name} Isn't Quantum-Safe", { name: one.name }), t("It's encrypted, but not against the computers of the future. Update Tailscale on this device."), [t("Open Away from Home"), "#/away"]);

  if (!closed || closed.other_ollama === null) unknown.push(t("whether another Ollama is open"));
  else if (closed.other_ollama) add("look", t("Another Ollama Is Open to Your Network"), t("It isn't AIDirectio's. Unless a firewall stops them, other devices can use it without a password. Stop it if you don't need it, or let it listen only on 127.0.0.1."));

  if ("problem" in chats) {
    const [title, text] = explainProblem(chats.problem) ?? explainProblem("failed")!;
    add("look", title, text);
  } else if (chats.unreadable) add("look", many(chats.unreadable, "{count} Saved Chat Can't Be Opened", "{count} Saved Chats Can't Be Opened"), t("The files are damaged or were changed. They were left as they are."));
  else add("private", t("Chats Are Encrypted on Disk"), t("The key is in your system's password store."));

  if (installed.length && !installed.some((one) => one.outdated)) add("private", t("Your Engines Are the Versions We Tested"), say(`${installed.map((one) => `${ENGINES[one.id].name} ${one.version}`).join(", ")}.`, t("Newer ones come with updates of AIDirectio.")));
  if (news === "unknown") unknown.push(t("whether there is a new version of AIDirectio"));
  else if (news === "current") add("private", t("AIDirectio Is Up to Date"), t("You have the newest version."));
  else if (news === "off") add("look", t("Nobody Looks for New Versions"), t("You switched this off. New versions may close security holes."), [t("Open Settings"), "#/settings"]);
  if (unknown.length) add("look", t("Not Everything Could Be Checked"), t("AIDirectio couldn't find out {unknown}. Try again. If this message stays, restart the computer.", { unknown: list(unknown, "disjunction") }));
  const order: Tone[] = ["exposed", "look", "private"];
  return found.sort((one, other) => order.indexOf(one.tone) - order.indexOf(other.tone));
}

/** The title of the page. `updates`: a message about updates is there too. */
export function headline(found: Finding[], updates: boolean): string {
  const count = (tone: Tone) => found.filter((one) => one.tone === tone).length;
  if (count("exposed")) return t("Something Is Exposed");
  const look = count("look") + (updates ? 1 : 0);
  return look ? many(look, "{count} Thing Needs a Look", "{count} Things Need a Look") : t("Everything Looks Good");
}

export type Backend = { look(): Promise<Facts> };
const or = <T>(asked: Promise<T>) => asked.catch(() => null);
const desktop: Backend = {
  look: async () => {
    const [closed, list, network, devices, chats] = await Promise.all([
      or(invoke<Closed>("closed_off")), or(engines.list()), or(tailscale.look()), or(invoke<Known[]>("devices")),
      invoke<{ unreadable: number }>("chats").catch((problem: unknown) => ({ problem })),
    ]);
    return { closed, engines: list, network, devices, chats };
  },
};
/** Made-up facts for the design preview in a web browser. */
export const sample = (): Backend => ({
  look: async () => ({
    closed: { services: true, only_owner: true, other_ollama: false },
    engines: await sampleEngines().list(), network: { ...(await sampleTailscale("connected").look()), open: true, closed: false },
    devices: await sampleDevices().devices(), chats: { unreadable: 0 },
  }),
});
export const backend: Backend = real ? desktop : sample();
