import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Options from "../screens/Options.svelte";
import { sample, WORDS, type Backend } from "./options";

let backend: Backend;
let shown: Record<string, unknown> | undefined;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async () => { await new Promise((done) => setTimeout(done)); flushSync(); };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name)!;
const field = (id: string) => document.getElementById(id) as HTMLInputElement;
const set = (id: string, value: string) => { field(id).value = value; for (const kind of ["input", "change"]) field(id).dispatchEvent(new Event(kind, { bubbles: true })); flushSync(); };
/** Picks from one of our own lists, by the name that is shown. */
const pick = (id: string, name: string) => { field(id).click(); flushSync(); [...document.querySelectorAll<HTMLElement>("[role=option]")].find((one) => one.textContent?.trim() === name)!.click(); flushSync(); };
const save = async () => { document.querySelector("form")!.requestSubmit(); await settle(); };
const show = async (id: "ollama" | "llama-cpp" = "llama-cpp") => { shown = mount(Options, { target: document.body, props: { id, backend } }); await settle(); };
beforeEach(() => { backend = sample("llama-cpp"); });
afterEach(() => { if (shown) unmount(shown); });

test("everything is automatic at first, and only what was set is saved", async () => {
  const saving = vi.spyOn(backend, "save");
  await show();
  expect(text()).toContain("llama.cpp: Advanced Options");
  expect(field("threads").value).toBe("");
  expect(button("Save").disabled).toBe(true);
  set("threads", "4");
  pick("context", "4,096 tokens");
  expect(text()).toContain("Not saved yet.");
  await save();
  expect(saving).toHaveBeenCalledWith({ context: "4096", threads: 4 });
  expect(text()).toContain("Saved. It applies from your next question.");
});

test("saved options are shown again, and can all go back to automatic", async () => {
  await backend.save({ temperature: 0.5, mmap: "off" });
  await show();
  expect(field("temperature").value).toBe("0.5");
  expect(field("mmap").textContent?.trim()).toBe("Off");
  button("Set All to Automatic").click();
  flushSync();
  expect(field("temperature").value).toBe("");
  expect(field("mmap").textContent?.trim()).toBe("Automatic");
  await save();
  expect((await backend.read()).chosen).toEqual({});
});

test("options that don't work together are explained and stay unsaved", async () => {
  backend.save = async () => { throw "precision-needs-flash"; };
  await show();
  pick("precision", "About Half the Memory (q8_0)");
  await save();
  expect(text()).toContain("These Two Options Don't Work Together");
  expect(text()).toContain("Not saved yet.");
});

test("every option has a name and an explanation", async () => {
  for (const id of ["ollama", "llama-cpp", "koboldcpp"] as const) {
    for (const one of (await sample(id).read()).settings) expect(WORDS[one.id]?.help, one.id).toBeTruthy();
  }
});
