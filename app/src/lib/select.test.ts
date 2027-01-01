import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Select from "./Select.svelte";

const names = ["Above", "English", "Deutsch", "Español (España)", "Español (Latinoamérica)", "Français"];
const chosen = vi.fn();
let shown: object;
beforeEach(() => {
  chosen.mockClear();
  shown = mount(Select, { target: document.body, props: { value: "1", choices: names.map((name, index) => ({ value: String(index), name })), choose: chosen, label: "Language", columns: 2, apart: true } });
  flushSync();
});
afterEach(() => unmount(shown));

const box = () => document.querySelector<HTMLButtonElement>("[role=combobox]")!;
const list = () => document.querySelector("[role=listbox]");
/** The one that Enter would take, as a screen reader hears it. */
const at = () => document.getElementById(box().getAttribute("aria-activedescendant") ?? "")?.textContent?.trim();
async function press(...keys: string[]) {
  for (const key of keys) {
    box().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    await new Promise((done) => setTimeout(done));
    flushSync();
  }
}

test("the keys do what they do in the system's own list", async () => {
  expect([box().getAttribute("aria-expanded"), list(), box().getAttribute("aria-label")]).toEqual(["false", null, "Language: English"]);
  await press("ArrowDown");
  expect([box().getAttribute("aria-expanded"), at()]).toEqual(["true", "English"]);
  await press("ArrowDown"); expect(at()).toBe("Deutsch");
  await press("End", "ArrowDown"); expect(at()).toBe("Français");
  await press("Home", "ArrowUp"); expect(at()).toBe("Above");
  // Moving alone changes nothing, and neither does Esc.
  await press("Escape");
  expect([list(), chosen.mock.calls]).toEqual([null, []]);
  await press("Enter", "ArrowDown", "Enter");
  expect([list(), chosen.mock.calls]).toEqual([null, [["2"]]]);
});

test("the arrows to the side go to the other column, and never out of the list", async () => {
  await press("Enter", "ArrowRight"); expect(at()).toBe("Español (Latinoamérica)");
  await press("ArrowRight"); expect(at()).toBe("Español (Latinoamérica)");
  await press("ArrowLeft"); expect(at()).toBe("English");
  await press("Home", "ArrowRight"); expect(at()).toBe("Above");
});

test("letters find a name, also without its accents, and the same letter goes on", async () => {
  await press("f"); expect(at()).toBe("Français");
  await press("Escape", "e"); expect(at()).toBe("Español (España)");
  await press("e"); expect(at()).toBe("Español (Latinoamérica)");
  await press("Escape", "d", "e", "u"); expect(at()).toBe("Deutsch");
});

test("a click beside it closes it, and the one that is chosen isn't chosen again", async () => {
  box().click(); flushSync();
  document.body.dispatchEvent(new Event("pointerdown", { bubbles: true })); flushSync();
  expect(list()).toBeNull();
  box().click(); flushSync();
  document.querySelector<HTMLElement>("[aria-selected=true]")!.click(); flushSync();
  expect([list(), chosen.mock.calls]).toEqual([null, []]);
});
