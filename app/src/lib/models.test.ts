import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Mine, Offer, Overview, Shown } from "./models";

type Input = Record<string, unknown> & { progress?: { onmessage(progress: unknown): void } };
const calls: string[] = [];
let answers: Record<string, (input: Input) => unknown>;
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => false,
  Channel: class { onmessage = (_: unknown) => {}; },
  invoke: async (name: string, input: Input = {}) => {
    const { progress: _, ...rest } = input;
    calls.push([name, ...Object.values(rest)].join(" "));
    return answers[name]?.(input);
  },
}));
const { default: ModelList } = await import("./ModelList.svelte");

const offer = (id: string, more: Partial<Offer>): Offer => ({ id, name: id, maker: "Maker", license: "Apache 2.0", good_for: "Talking.", size: 5.6e9, fit: "card", suggested: null, installed: false, ...more });
const shown = (number: number, more: Partial<Shown> = {}): Shown => ({ number, source: "hugging-face", title: `Version ${number}`, license: "mit", size: number * 1e9, fit: "card", listed: null, ...more });
let offers: Offer[];
let own: Mine[];
let folder: Overview["folder"];
let page: Record<string, unknown>;
const text = () => document.body.textContent ?? "";
const settle = async () => { for (let i = 0; i < 3; i++) { await new Promise((done) => setTimeout(done)); flushSync(); } };
const buttons = (name: string) => [...document.querySelectorAll("button")].filter((one) => one.textContent?.trim() === name);
const click = async (name: string, which = 0) => { buttons(name)[which]!.click(); await settle(); };
const type = async (words: string) => {
  const field = document.querySelector("input")!;
  field.value = words;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  field.form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  await settle();
};
const show = async () => { page = mount(ModelList, { target: document.body }); await settle(); calls.length = 0; };
beforeEach(() => {
  offers = [offer("small", { suggested: "fastest" }), offer("middle", { installed: true }), offer("best", { suggested: "balanced" }), offer("huge", { fit: "too-big" })];
  own = [];
  folder = { path: "/var/lib/aidirectio/ollama/models", chosen: false, here: true, free: 9e10 };
  answers = {
    models: () => ({ computer: { card_mib: 8188, memory_mib: 96155 }, offers, own, folder }),
    models_folder: () => folder,
  };
});
afterEach(() => unmount(page));

test("suggests what suits this computer, and shows the rest on request", async () => {
  await show();
  expect(text()).toContain("You have 8 GB of memory on your graphics card and 94 GB of RAM.");
  expect([...document.querySelectorAll(".tag")].map((one) => one.textContent)).toEqual(["Best Balance", "Fastest"]);
  expect(text()).toContain("middle");
  expect(text()).not.toContain("huge");
  await click("Show All 4 Models");
  expect(buttons("Download").map((one) => one.disabled)).toEqual([false, false, true]);
});

test("a model that doesn't fit on the drive can't be started", async () => {
  folder = { ...folder, free: 6e9 };
  await show();
  expect(text()).toContain("Not enough free space");
  expect(buttons("Download").every((one) => one.disabled)).toBe(true);
});

test("downloads one model at a time and shows how far it is", async () => {
  let finish = () => {};
  answers.add_model = ({ progress }) => {
    progress!.onmessage({ stage: "downloading", bytes: 1.4e9, total: 5.6e9 });
    return new Promise<void>((done) => (finish = () => { progress!.onmessage({ stage: "copying", bytes: 1e9, total: 5.6e9 }); offers[2]!.installed = true; setTimeout(done, 40); }));
  };
  await show();
  await click("Download");
  expect(calls).toEqual(["add_model best"]);
  expect(text()).toContain("Downloading: 1.4 GB of 5.6 GB");
  expect(buttons("Delete…")[0]!.disabled).toBe(true);
  finish();
  await settle();
  expect(text()).toContain("Putting it in place");
  expect(buttons("Stop")).toHaveLength(0);
  await new Promise((done) => setTimeout(done, 60));
  await settle();
  expect(buttons("Delete…")).toHaveLength(2);
});

test("a model from Hugging Face is added only after a warning", async () => {
  answers.search_hugging_face = () => [{ id: "someone/model", downloads: 5000 }];
  answers.hugging_face_versions = () => [shown(3), shown(5), shown(40, { fit: "slow" })];
  answers.add_found_model = () => { own = [{ source: "hugging-face", name: "someone-model", size: 5e9, fit: "card" }]; };
  await show();
  await click("Hugging Face");
  expect(calls, "nothing is sent before the search").toEqual([]);
  await type("some model");
  await click("Show Versions");
  expect([...document.querySelectorAll("li")].find((one) => one.textContent?.includes("Fits Best"))?.textContent).toContain("Version 5");
  await click("Add…", 1);
  expect(text()).toContain("Not Checked by AIDirectio");
  expect(calls).toEqual(["search_hugging_face some model", "hugging_face_versions someone/model"]);
  await click("Cancel");
  await click("Add…", 1);
  await click("Add It Anyway");
  expect(calls).toContain("add_found_model 5");
  expect(document.querySelector(".tag.warn")?.textContent).toBe("Not Checked by AIDirectio");
  await click("Delete…", 1);
  await click("Delete Model");
  expect(calls).toContain("remove_own_model hugging-face someone-model");
});

test("a model that is on our list needs no warning", async () => {
  answers.look_up_ollama = () => [shown(1, { source: "ollama", listed: "Qwen 3.5 9B" })];
  await show();
  await type("qwen3.5:9b");
  expect(text()).toContain("from our own list");
  await click("Add…");
  expect(calls).toContain("add_found_model 1");
});

test("a file of the user's is added after a warning too, and problems are explained", async () => {
  answers.choose_model_file = () => Promise.reject("not-a-model");
  await show();
  await click("File on This Computer");
  await click("Choose a File…");
  expect(text()).toContain("Not a Model File");
  answers.choose_model_file = () => [shown(7, { source: "file", title: "mine.gguf" })];
  await click("Choose a File…");
  await click("Add…");
  expect(text()).toContain("We can't tell where the file comes from");
  expect(calls.some((one) => one.startsWith("add_found_model"))).toBe(false);
});

test("the folder is moved on request, and can be changed when its drive is gone", async () => {
  await show();
  expect(text()).toContain("90.0 GB free");
  await click("Change the Folder…");
  expect(buttons("Use the Usual Folder")).toHaveLength(0);
  await click("Choose a Folder…");
  expect(calls).toContain("choose_models_folder");
  unmount(page);
  folder = { path: "/mnt/x/aidirectio-models", chosen: true, here: false, free: null };
  answers.models = () => Promise.reject("folder-missing");
  await show();
  expect(text()).toContain("The Folder for Models Is Missing");
  await click("Change the Folder…");
  await click("Use the Usual Folder");
  expect(calls).toContain("use_default_folder");
});

test("deleting asks first", async () => {
  await show();
  await click("Delete…");
  expect(calls).toEqual([]);
  await click("Delete Model");
  expect(calls).toContain("remove_model middle");
});

test("says when the engine doesn't answer, and tries again", async () => {
  const good = answers.models!;
  answers.models = () => Promise.reject("engine-away");
  await show();
  expect(text()).toContain("The Engine Doesn't Answer");
  answers.models = good;
  await click("Try Again");
  expect(text()).toContain("best");
  expect(document.querySelector(".notice")).toBeNull();
});
