import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { place, sum, type Backend, type Now } from "../lib/dashboard";
import { wrongWords } from "../lib/titles";
import Dashboard from "./Dashboard.svelte";

const card = { asleep: false, name: "Card", percent: 40, used_mib: 4096, memory_mib: 8188, celsius: 60, watts: 30 };
const model = { engine: "ollama" as const, source: "list", name: "small", title: "Small One", size: 4e9, on_card: 3e9, context: 8192 };
const calm: Now = {
  readings: { processor_percent: 12, memory_used_mib: 20480, memory_mib: 96155, card },
  engine: "running", chosen: "ollama", loaded: [model], answering: false, speed: null, drive: { free: 2e11, total: 5e11 },
};
let now: Now;
let page: Record<string, unknown>;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const tick = async (time = 0) => { await vi.advanceTimersByTimeAsync(time); flushSync(); };
const show = async (backend: Partial<Backend> = {}) => { page = mount(Dashboard, { target: document.body, props: { backend: { look: async () => now, unload: async () => {}, ...backend } } }); await tick(); };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent === name);

beforeEach(() => { vi.useFakeTimers(); now = calm; });
afterEach(async () => { await unmount(page); vi.useRealTimers(); });

test("shows the numbers and keeps one minute of them", async () => {
  await show();
  expect(text()).toContain("Everything Is Running Well");
  expect(text()).toContain("4 GB of 8 GB");
  now = { ...calm, readings: { ...calm.readings, processor_percent: 90 } };
  await tick(2000);
  button("Show as Numbers")!.click();
  flushSync();
  expect(text()).toContain("Processor (%)901290");
  await tick(70_000);
  expect(text()).toContain("Processor (%)909090");
});

test("what the computer doesn't tell isn't shown", async () => {
  now = { ...calm, readings: { processor_percent: null, memory_used_mib: 1024, memory_mib: 2048, card: { ...card, asleep: true, percent: null, used_mib: null, celsius: null, watts: null } } };
  await show();
  expect(text()).toContain("Asleep");
  expect([...document.querySelectorAll(".spark")]).toHaveLength(1);
  expect(text()).not.toMatch(/null|NaN|undefined/);
});

test("the memory can be freed, but not while an answer is written", async () => {
  const unload = vi.fn(async () => { now = { ...now, loaded: [] }; });
  now = { ...calm, answering: true };
  await show({ unload });
  expect(button("Free This Memory")!.disabled).toBe(true);
  now = calm;
  await tick(2000);
  button("Free This Memory")!.click();
  await tick();
  expect(unload).toHaveBeenCalledOnce();
  expect(text()).toContain("No model is loaded");
});

test("stops looking when the screen is left, and says when looking fails", async () => {
  const look = vi.fn(async () => { throw "failed"; });
  await show({ look });
  expect(text()).toContain("No New Numbers");
  await unmount(page);
  const before = look.mock.calls.length;
  await tick(10_000);
  expect(look.mock.calls.length).toBe(before);
  await show();
});

test("names the most important problem", async () => {
  await show();
  const about = (more: Partial<Now>, hot = {}) => sum({ ...calm, ...more, readings: { ...calm.readings, ...hot } });
  const cases: [Partial<Now>, object, string][] = [
    [{ engine: "missing" }, {}, "Ollama Isn't Installed"],
    [{ engine: "outdated" }, {}, "A Small Update Is Needed"],
    [{ engine: "failed", drive: null }, {}, "The Folder for Models Is Missing"],
    [{ engine: "failed" }, {}, "Ollama Couldn't Start"],
    [{ engine: "silent" }, {}, "Ollama Doesn't Answer"],
    [{ drive: { free: 1e9, total: 5e11 } }, {}, "The Drive with Your Models Is Almost Full"],
    [{}, { card: { ...card, celsius: 90 } }, "Your Graphics Card Is Very Hot"],
    [{}, { memory_used_mib: 95000 }, "The Memory Is Almost Full"],
    [{ loaded: [{ ...model, on_card: 0 }] }, {}, "Small One Doesn't Use Your Graphics Card"],
    [{ loaded: [{ ...model, on_card: 0 }] }, { card: null }, "Everything Is Running Well"],
    [{ engine: "resting", loaded: [] }, {}, "Everything Is Fine"],
    [{ engine: "resting", loaded: [{ ...model, engine: "llama-cpp" }] }, {}, "Everything Is Running Well"],
  ];
  for (const [more, hot, title] of cases) {
    const found = about(more, hot);
    expect(found.title).toBe(title);
    expect(wrongWords(title)).toEqual([]);
    if (found.link) expect(wrongWords(found.link[0])).toEqual([]);
  }
  expect([0, 1, 3.999e9, 4e9].map((on_card) => place({ ...model, on_card }))).toEqual([
    "All of it is in the computer's memory.", "1% is on the graphics card, the rest in the computer's memory.",
    "99% is on the graphics card, the rest in the computer's memory.", "All of it is on the graphics card.",
  ]);
});
