import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, test } from "vitest";
import { headline, judge, sample, type Backend, type Facts } from "../lib/security";
import { Updates, type Backend as Updating, type Need } from "../lib/updates.svelte";
import NewVersion from "../lib/NewVersion.svelte";
import Security from "./Security.svelte";

let page: Record<string, unknown> | undefined;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async () => { for (let i = 0; i < 4; i++) { await new Promise((done) => setTimeout(done)); flushSync(); } };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
const click = async (name: string) => { button(name)!.click(); await settle(); };
const show = async (backend: Backend, updating: Updating = { needs: async () => [], run: async () => {} }) => {
  page = mount(Security, { target: document.body, props: { backend, updates: new Updates(updating) } });
  await settle();
};
afterEach(async () => { if (page) await unmount(page); page = undefined; });

test("a new version of AIDirectio is offered on every screen, and installed by one click", async () => {
  const renewed: string[] = [];
  let fail = true;
  let version = "";
  const asked: boolean[] = [];
  const updates = new Updates({
    needs: async () => [], run: async () => {},
    news: async (now) => { asked.push(now); return version ? { state: "new", version } : { state: "current" }; },
    renew: async (tell) => { renewed.push(version); tell({ stage: "installing" }); await Promise.resolve(); if (fail) throw "not-genuine"; },
  });
  page = mount(NewVersion, { target: document.body, props: { updates } });
  await settle();
  expect(document.body.textContent!.trim()).toBe("");
  version = "9.1.0";
  await updates.ask(true);
  flushSync();
  expect(asked).toEqual([false, true]);
  expect(text()).toContain("AIDirectio 9.1.0 Is Ready");
  expect(renewed).toEqual([]);
  await click("Update");
  expect(text()).toContain("The Download Isn't Genuine");
  fail = false;
  await click("Update");
  expect(renewed).toHaveLength(2);
  // The new window comes now, so this one offers nothing any more.
  expect(button("Update")).toBeUndefined();
});

const now = 1_800_000_000;
const facts = await sample().look();
const calm: Facts = { ...facts, devices: [{ id: "a", name: "My Phone", added: now, seen: now, chats: false, incognito: true }] };
const about = (more: Partial<Facts>) => judge({ ...calm, ...more }, "nothing", now);

test("a removed device is gone after checking again", async () => {
  let devices = [{ id: "a", name: "Old Tablet", added: 0, seen: Date.now() / 1000 - 94.5 * 86400, chats: false, incognito: true }];
  await show({ look: async () => ({ ...calm, devices }) });
  expect(text()).toContain("1 Thing Needs a Look");
  expect(text()).toContain("Old Tablet Hasn't Been Used for 94 Days");
  devices = [];
  await click("Check Again");
  expect(text()).not.toContain("Old Tablet");
  expect(text()).toContain("Everything Looks Good");
});

test("an update is offered only if there is one, and runs right here", async () => {
  await show({ look: async () => calm });
  expect(button("Update")).toBeUndefined();
  await unmount(page!);
  let needs: Need[] = [{ what: "ollama", download: 1.8e9 }, { what: "koboldcpp", download: 7e8 }];
  const ran: string[] = [];
  let finish = () => {};
  await show({ look: async () => calm }, {
    needs: async () => needs,
    run: async (what, tell) => {
      ran.push(what);
      tell({ stage: "downloading", bytes: 9e8, total: 1.8e9 });
      await new Promise<void>((done) => (finish = done));
    },
  });
  expect(text()).toContain("For Ollama and KoboldCpp. It downloads 2.5 GB");
  const before = location.hash;
  await click("Update");
  expect(text()).toContain("Updating Ollama");
  expect(text()).toContain("0.9 of 1.8 GB");
  finish();
  await settle();
  expect(text()).toContain("Updating KoboldCpp");
  needs = [];
  finish();
  await settle();
  expect(ran).toEqual(["ollama", "koboldcpp"]);
  expect(text()).toContain("Everything Looks Good");
  expect(location.hash).toBe(before);
});

test("an update that fails says why and stays on offer", async () => {
  await show({ look: async () => calm }, { needs: async () => [{ what: "parts", download: 0 }], run: async () => { throw "no-password"; } });
  await click("Update");
  expect(text()).toContain("Your Password Is Needed");
  expect(button("Update")).toBeDefined();
});

test("what couldn't be found out is never called safe", () => {
  const found = about({ closed: null, engines: null, network: null, devices: null, chats: { problem: "password-store-locked" } });
  expect(found.map((one) => one.tone)).not.toContain("private");
  expect(found.map((one) => one.title)).toEqual(["Your Password Store Is Locked", "Not Everything Could Be Checked"]);
  const open = about({ closed: { services: null, only_owner: true, other_ollama: false } });
  expect(headline(open, false)).toBe("1 Thing Needs a Look");
  expect(judge(calm, "unknown", now).at(0)!.text).toContain("whether there is a new version");
  expect(judge(calm, "off", now).at(0)!.tone).toBe("look");
  expect(judge(calm, "current", now).map((one) => one.title)).toContain("AIDirectio Is Up to Date");
});

test("names each problem, the worst first", () => {
  const network = facts.network!;
  const closed = facts.closed!;
  expect(headline(about({}), false)).toBe("Everything Looks Good");
  expect(headline(about({}), true)).toBe("1 Thing Needs a Look");
  const cases: [Partial<Facts>, string][] = [
    [{ closed: { ...closed, services: false } }, "An Engine Isn't Closed Off"],
    [{ closed: { ...closed, only_owner: false } }, "Another Account May Use AIDirectio"],
    [{ closed: { ...closed, other_ollama: true } }, "Another Ollama Is Open to Your Network"],
    [{ engines: [] }, "Ollama Isn't Installed"],
    [{ network: { ...network, open: false } }, "Your Tailscale Devices Can Connect to This Computer"],
    [{ network: { ...network, outdated: true } }, "Tailscale Needs an Update"],
    [{ network: { ...network, devices: [{ name: "my-phone", system: "android", online: true, safety: "ordinary" }] } }, "The Connection to my-phone Isn't Quantum-Safe"],
    [{ chats: { unreadable: 1 } }, "1 Saved Chat Can't Be Opened"],
  ];
  for (const [more, title] of cases) expect(about(more)[0]!.title).toBe(title);
  expect(about({ network: { ...network, open: false, ours: false } }).every((one) => one.tone === "private")).toBe(true);
  expect(headline(about({ closed: { ...closed, services: false, other_ollama: true } }), true)).toBe("Something Is Exposed");
});
