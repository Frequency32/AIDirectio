import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Engines from "./Engines.svelte";
import { sample, type Backend } from "./engines";
import { explainProblem } from "./ollama";

let backend: Backend;
let shown: Record<string, unknown>;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async () => { await new Promise((done) => setTimeout(done)); flushSync(); };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
const click = async (name: string) => { button(name)!.click(); await settle(); };
const pick = async (id: string) => { document.querySelector<HTMLInputElement>(`input[value="${id}"]`)!.click(); await settle(); };
const show = async () => { shown = mount(Engines, { target: document.body, props: { backend } }); await settle(); };
beforeEach(() => { backend = sample(); });
afterEach(() => unmount(shown));

test("shows which engine is used, and changes it only on request", async () => {
  const choose = vi.spyOn(backend, "choose");
  await show();
  expect(document.querySelector<HTMLInputElement>("input:checked")!.value).toBe("ollama");
  expect(text()).toContain("Ollama answers your chats.");
  await pick("llama-cpp");
  expect(choose).not.toHaveBeenCalled();
  await click("Use llama.cpp for Chats");
  expect(choose).toHaveBeenCalledWith("llama-cpp");
  expect(text()).toContain("llama.cpp answers your chats.");
});

test("installs an engine after a click, shows the download, and then uses it", async () => {
  let finish = () => {};
  const install = backend.install;
  backend.install = async (id, tell) => {
    tell({ stage: "downloading", bytes: 3e8, total: 7e8 });
    await new Promise<void>((done) => (finish = done));
    return install(id, tell);
  };
  await show();
  await pick("koboldcpp");
  expect(text()).toContain("downloads 0.7 GB");
  await click("Download and Install");
  expect(text()).toContain("0.3 of 0.7 GB");
  expect(document.querySelector("fieldset")!.disabled).toBe(true);
  finish();
  await settle();
  expect(text()).toContain("KoboldCpp answers your chats.");
  expect(text()).toContain("can take a few minutes");
});

test("a problem is explained, and nothing else is chosen", async () => {
  backend.install = async () => { throw "not-starting"; };
  await show();
  await pick("koboldcpp");
  await click("Download and Install");
  expect(text()).toContain("This Engine Doesn't Run Here");
  expect((await backend.list()).find((one) => one.chosen)!.id).toBe("ollama");
  expect(explainProblem("only-ollama")![0]).toContain("Only with Ollama");
});

test("removing asks first, and Ollama takes over", async () => {
  await backend.choose("llama-cpp");
  const remove = vi.spyOn(backend, "remove");
  await show();
  expect(document.querySelector<HTMLInputElement>("input:checked")!.value).toBe("llama-cpp");
  await click("Remove llama.cpp…");
  expect(remove).not.toHaveBeenCalled();
  await click("Remove llama.cpp");
  expect(remove).toHaveBeenCalledWith("llama-cpp");
  expect(button("Download and Install")).toBeDefined();
  await pick("ollama");
  expect(text()).toContain("Ollama answers your chats.");
});

test("the advanced options are beside the removal, but not in the first-time setup", async () => {
  await show();
  await pick("llama-cpp");
  expect(button("Advanced Options")).toBeUndefined();
  unmount(shown);
  const tune = vi.spyOn(backend, "tune").mockResolvedValue();
  shown = mount(Engines, { target: document.body, props: { backend, advanced: true } });
  await settle();
  await pick("llama-cpp");
  expect(button("Advanced Options")!.nextElementSibling!.textContent).toBe("Remove llama.cpp…");
  await click("Advanced Options");
  expect(tune).toHaveBeenCalledWith("llama-cpp");
});
