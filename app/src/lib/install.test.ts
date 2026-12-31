import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const calls: string[] = [];
let version: string | null;
let install: (tell: (progress: unknown) => void) => Promise<void>;
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => false,
  Channel: class { onmessage = (_: unknown) => {}; },
  invoke: (name: string, input?: { progress?: { onmessage(progress: unknown): void }; models?: boolean }) => {
    calls.push(input?.models === undefined ? name : `${name} ${input.models}`);
    if (name === "ollama_version") return Promise.resolve(version);
    if (name === "ollama_outdated") return Promise.resolve(false);
    if (name === "install_ollama") return install((progress) => input!.progress!.onmessage(progress));
    if (name === "remove_ollama") version = null;
    return Promise.resolve();
  },
}));
const { default: OllamaInstall } = await import("./OllamaInstall.svelte");
const { explainProblem } = await import("./ollama");

let shown: Record<string, unknown>;
const text = () => document.body.textContent ?? "";
const settle = async () => { await new Promise((done) => setTimeout(done)); flushSync(); };
async function click(name: string) {
  [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name)!.click();
  await settle();
}
beforeEach(async () => { calls.length = 0; version = null; });
const show = async () => { shown = mount(OllamaInstall, { target: document.body }); await settle(); };
afterEach(() => unmount(shown));

test("nothing is installed before the click, and the changes are listed", async () => {
  await show();
  expect(calls).toEqual(["ollama_outdated", "ollama_version"]);
  for (const place of ["/opt/aidirectio", "/var/lib/aidirectio", "Two system users", "service files"]) expect(text()).toContain(place);
});

test("shows the download, the password, and the result", async () => {
  let finish = () => {};
  install = (tell) => {
    tell({ stage: "downloading", bytes: 9e8, total: 1.8e9 });
    return new Promise((done) => (finish = () => { tell({ stage: "installing" }); version = "1.2.3"; setTimeout(done, 20); }));
  };
  await show();
  await click("Download and Install");
  expect(text()).toContain("0.9 of 1.8 GB");
  finish();
  await settle();
  expect(text()).toContain("Type your password");
  await new Promise((done) => setTimeout(done, 40));
  flushSync();
  expect(text()).toContain("Version 1.2.3");
});

test("a problem is explained and can be tried again; stopping is no problem", async () => {
  install = () => Promise.reject("no-password");
  await show();
  await click("Download and Install");
  expect(text()).toContain("Your Password Is Needed");
  install = () => Promise.reject("cancelled");
  await click("Download and Install");
  expect(document.querySelector(".notice")).toBeNull();
  expect(explainProblem("something new")?.[0]).toBe("That Didn't Work");
});

test("removing asks first, and models are deleted only on request", async () => {
  version = "1.2.3";
  await show();
  await click("Remove Ollama…");
  expect(calls).toEqual(["ollama_outdated", "ollama_version"]);
  await click("Remove, but Keep Models");
  expect(calls).toContain("remove_ollama false");
  expect(text()).toContain("Install Ollama");
});
