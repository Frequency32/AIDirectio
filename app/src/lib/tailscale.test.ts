import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import { sample, type Backend, type Stage } from "./tailscale";
import Tailscale from "./Tailscale.svelte";

let shown: Record<string, unknown>;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async (time = 0) => { await new Promise((done) => setTimeout(done, time)); flushSync(); };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
const click = async (name: string) => { button(name)!.click(); await settle(); };
const show = async (backend: Backend, pause = 100000) => { shown = mount(Tailscale, { target: document.body, props: { backend, pause } }); await settle(); };
afterEach(() => unmount(shown));

test("installs after a click, opens the page once, and goes on by itself", async () => {
  const backend = sample();
  const [setUp, open] = [vi.spyOn(backend, "setUp"), vi.spyOn(backend, "openSignIn")];
  let signedIn = false;
  open.mockImplementation(async () => true);
  const look = backend.look;
  backend.look = async () => (signedIn ? sample("connected").look() : look());
  await show(backend, 5);
  expect(text()).toContain("learns your devices' names");
  expect(setUp).not.toHaveBeenCalled();
  await click("Install Tailscale");
  await settle(40);
  expect(open).toHaveBeenCalledOnce();
  expect(text()).toContain("never sees your password");
  signedIn = true;
  await settle(40);
  expect(text()).toContain("This Computer Is in Your Private Network");
  expect(text()).toContain("Quantum-safe connection");
  expect(text()).toContain("accepts nothing from other devices yet");
});

test("a page that waits already isn't opened without a click", async () => {
  const backend = sample("waiting");
  const open = vi.spyOn(backend, "openSignIn").mockResolvedValue(false);
  await show(backend);
  expect(open).not.toHaveBeenCalled();
  await click("Open the Page Again");
  expect(open).toHaveBeenCalledOnce();
  expect(text()).toContain("The Page Didn't Open");
});

test("the console opens with a click, also for a Tailscale of the user", async () => {
  const backend = sample("connected");
  const usual = await backend.look();
  backend.look = async () => ({ ...usual, ours: false });
  const open = vi.spyOn(backend, "openConsole").mockResolvedValue(false);
  await show(backend);
  expect(open).not.toHaveBeenCalled();
  await click("Open Tailscale Console");
  expect(open).toHaveBeenCalledOnce();
  expect(text()).toContain("No web browser could be opened");
  unmount(shown);
  await show(sample("missing"));
  expect(button("Open Tailscale Console")).toBeUndefined();
});

test("every stage says what to do", async () => {
  const stages: [Stage, string][] = [["missing", "Install Tailscale"], ["off", "Turn It On"], ["paused", "Turn It On"], ["signed-out", "Sign In"], ["waiting", "Open the Page Again"]];
  for (const [stage, name] of stages) {
    await show(sample(stage));
    expect(button(name), stage).toBeDefined();
    unmount(shown);
  }
  await show(sample("approval"));
  expect(text()).toContain("Needs Approval");
});

test("a Tailscale of the user can't be removed here, and an old one is noticed", async () => {
  const backend = sample("connected");
  const usual = await backend.look();
  backend.look = async () => ({ ...usual, ours: false, closed: false, outdated: true, version: "1.102.5" });
  await show(backend);
  expect(button("Remove Tailscale…")).toBeUndefined();
  expect(text()).toContain("Tailscale Needs an Update");
  expect(text()).toContain("leaves it as it is");
});

test("problems are explained, and removing asks first", async () => {
  const backend = sample("connected");
  const remove = vi.spyOn(backend, "remove").mockRejectedValueOnce("tailscale-failed");
  await show(backend);
  await click("Remove Tailscale…");
  expect(remove).not.toHaveBeenCalled();
  await click("Remove Tailscale");
  expect(text()).toContain("That Didn't Work with Tailscale");
});
