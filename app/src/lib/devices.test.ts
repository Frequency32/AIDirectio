import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import Devices from "../screens/Devices.svelte";
import { sample, when, wrongName, type Backend, type Stage } from "./devices";

let shown: Record<string, unknown> | undefined;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async (time = 0) => { await new Promise((done) => setTimeout(done, time)); flushSync(); };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
const click = async (name: string) => { button(name)!.click(); await settle(5); };
const show = async (backend: Backend, pause = 5) => { shown = mount(Devices, { target: document.body, props: { backend, pause } }); await settle(5); };
const close = async () => { if (shown) await unmount(shown); shown = undefined; };
afterEach(close);

test("the door opens only with certificates and a good name", async () => {
  const backend = sample({ open: false, certificates: false });
  const open = vi.spyOn(backend, "open");
  await show(backend);
  expect(text()).toContain("on a public list for good");
  expect(button("Let My Devices In")!.disabled).toBe(true);
  await click("Open Tailscale's Page");
  await settle(20);
  const field = document.querySelector("input")!;
  field.value = "My Laptop";
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  expect(button("Let My Devices In")!.disabled).toBe(true);
  field.value = "home";
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  await click("Let My Devices In");
  expect(open).toHaveBeenCalledExactlyOnceWith("home");
  expect(button("Add a Device")).toBeDefined();
});

test("the page's address is shown, opened by the system, and adds nobody", async () => {
  const backend = sample();
  const [open, begin] = [vi.spyOn(backend, "openWebPage"), vi.spyOn(backend, "begin")];
  await show(backend);
  await click("Access through Web");
  expect(document.querySelector("dialog svg path")).not.toBeNull();
  expect(open).not.toHaveBeenCalled();
  await click("https://home.example.ts.net");
  expect(open).toHaveBeenCalledExactlyOnceWith();
  open.mockResolvedValueOnce(false);
  await click("https://home.example.ts.net");
  expect(text()).toContain("Your browser didn't open");
  await click("Close");
  expect(document.querySelector("dialog")).toBeNull();
  expect(begin).not.toHaveBeenCalled();
});

test("the number on the screen is the one that is allowed", async () => {
  const backend = sample();
  let stage: Stage = { stage: "shown", seconds: 99 };
  backend.stage = async () => stage;
  const allow = vi.spyOn(backend, "allow");
  await show(backend);
  await click("Add a Device");
  expect(document.querySelector("svg path")).not.toBeNull();
  expect(text()).toContain("It runs out in 99 seconds.");
  stage = { stage: "asked", name: "Android Phone", number: "012345" };
  await settle(20);
  expect(text()).toContain("012 345");
  expect(allow).not.toHaveBeenCalled();
  await click("Yes, Allow It");
  expect(allow).toHaveBeenCalledExactlyOnceWith("012345");
  expect(text()).toContain("Your Device Is Added");
  expect(document.querySelectorAll("li")).toHaveLength(3);
});

test("a code ends when it's refused, runs out, or nobody looks", async () => {
  const backend = sample();
  const cancel = vi.spyOn(backend, "cancel");
  const allow = vi.spyOn(backend, "allow");
  await show(backend);
  await click("Add a Device");
  await settle(40);
  await click("No, Refuse It");
  expect([cancel.mock.calls.length, allow.mock.calls.length]).toEqual([1, 0]);
  await click("Add a Device");
  backend.stage = async () => ({ stage: "none" });
  await settle(20);
  expect(text()).toContain("This Code Ran Out");
  backend.stage = async () => ({ stage: "shown", seconds: 5 });
  await click("Add a Device");
  await close();
  expect(cancel).toHaveBeenCalledTimes(2);
});

test("says what is missing first", async () => {
  const connected = await sample().network();
  for (const [change, words] of [[{ stage: "signed-out", open: false }, "First, Connect Tailscale"], [{ ours: false, open: false }, "Your Own Tailscale"]] as const) {
    await show({ ...sample(), network: async () => ({ ...connected, ...change }) });
    expect(text()).toContain(words);
    expect(button("Add a Device")).toBeUndefined();
    await close();
  }
  await show({ ...sample(), ready: async () => false });
  expect(text()).toContain("Your AI Needs to Be Ready");
});

test("without a certificate nobody is added, and it can be checked again", async () => {
  const backend = sample({ open: false });
  const open = backend.open;
  backend.open = async (name) => { await open(name); throw "no-certificate"; };
  await show(backend);
  await click("Let My Devices In");
  await settle(20);
  expect(button("Add a Device")).toBeUndefined();
  await click("Check Again");
  expect(button("Add a Device")).toBeDefined();
});

test("removing a device and closing the door ask first", async () => {
  const backend = sample();
  const [remove, shut] = [vi.spyOn(backend, "remove"), vi.spyOn(backend, "close")];
  await show(backend);
  await click("Remove…");
  await click("Close It…");
  expect([remove.mock.calls.length, shut.mock.calls.length]).toEqual([0, 0]);
  await click("Remove Access");
  expect(remove).toHaveBeenCalledExactlyOnceWith("a1");
  await click("Close It Now");
  expect(text()).toContain("Let Your Devices In");
});

test("only the owner's click lets a device see the saved chats", async () => {
  const backend = sample();
  const share = vi.spyOn(backend, "share");
  await show(backend);
  const box = () => [...document.querySelectorAll<HTMLInputElement>(".share input")].at(-1)!;
  expect(box().checked).toBe(false);
  box().click();
  await settle(5);
  expect(share).toHaveBeenCalledExactlyOnceWith("b2", true);
  // Only now does the other one mean something.
  const incognito = vi.spyOn(backend, "incognito");
  expect(text().match(/May Use Incognito/g)).toHaveLength(2);
  expect(box().checked).toBe(true);
  box().click();
  await settle(5);
  expect(incognito).toHaveBeenCalledExactlyOnceWith("b2", false);
  expect(box().checked).toBe(false);
  backend.incognito = async () => { throw "engine-away"; };
  box().click();
  await settle(5);
  expect(box().checked).toBe(false);
});

test("names and times", () => {
  for (const good of ["home", "my-ai-2"]) expect(wrongName(good)).toBeUndefined();
  for (const bad of ["", "-home", "home-", "Home", "a b", "a".repeat(31)]) expect(wrongName(bad)).toBeDefined();
  expect([when(990, 1000), when(1000, 9000), when(0, 90000), when(0, 86400 * 94)]).toEqual(["in the last hour", "in the last 24 hours", "yesterday", "94 days ago"]);
});
