import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, expect, test } from "vitest";
import Away from "./Away.svelte";
import Settings from "./Settings.svelte";
import Setup from "./Setup.svelte";
import { explain } from "../lib/computer";
import { HOMES } from "../lib/connection";
import { reports } from "../lib/sample";

let shown: Record<string, unknown> | undefined;
const show = (screen: Component) => { shown = mount(screen, { target: document.body }); flushSync(); };
const text = () => document.body.textContent ?? "";
function click(name: string) {
  const button = [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
  if (!button) throw new Error(`No button "${name}"`);
  button.click();
  flushSync();
}
afterEach(async () => { if (shown) await unmount(shown); shown = undefined; location.hash = ""; });

test("every result of the computer check can be previewed, with its button marked", async () => {
  location.hash = "#/setup/2";
  dispatchEvent(new HashChangeEvent("hashchange"));
  show(Setup);
  for (const { name, report } of reports) {
    click(name);
    const { title, steps } = explain(report);
    expect(document.querySelector("h3")?.textContent).toBe(title);
    expect(document.querySelectorAll(".fix li")).toHaveLength(steps.length);
    expect(text().includes("Open the Official Guide")).toBe(report.guide !== null);
    const pressed = [...document.querySelectorAll('[aria-pressed="true"]')].map((one) => one.textContent);
    expect(pressed).toEqual([name]);
  }
});

test("the network is checked only after a click, and WireGuard needs an own address", async () => {
  show(Away);
  expect(text()).not.toContain("Set Up WireGuard");
  click("Check My Connection");
  await new Promise((done) => setTimeout(done));
  flushSync();
  for (const network of Object.values(HOMES)) {
    click(network.name);
    expect(text().includes("Set Up WireGuard")).toBe(network === HOMES.own);
  }
});

test("deleting all chats asks first", async () => {
  show(Settings);
  click("Delete All Chats…");
  expect(text()).toContain("can't be undone");
  click("Delete All Chats");
  await new Promise((done) => setTimeout(done));
  flushSync();
  expect(text()).toContain("All chats and their key are deleted.");
});

test("deleting everything needs the word DELETE", () => {
  show(Settings);
  click("Delete Everything…");
  const last = () => [...document.querySelectorAll("button")].at(-1)!;
  expect(last().disabled).toBe(true);
  const input = document.querySelector<HTMLInputElement>("input.field")!;
  input.value = "DELETE";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  expect(last().disabled).toBe(false);
  // In the design preview it only says so.
  last().click();
  flushSync();
  expect(text()).toContain("In the real app");
});

test("starting with the session is off until the user wants it", () => {
  show(Settings);
  const box = [...document.querySelectorAll("label")].find((one) => one.textContent?.includes("when I log in"))!.querySelector("input")!;
  expect(box.checked).toBe(false);
});

test("closing the window keeps AIDirectio running until the user wants something else", () => {
  show(Settings);
  const ways = [...document.querySelectorAll<HTMLInputElement>('input[name="after"]')];
  expect(ways.map((one) => [one.value, one.checked])).toEqual([["stay", true], ["exit", false]]);
  // Without an icon in the task bar, this is the only way to exit.
  expect([...document.querySelectorAll("button")].some((one) => one.textContent === "Exit the Program")).toBe(true);
});

test("the log shows everything, or only problems", async () => {
  HTMLDialogElement.prototype.showModal ??= () => {};
  show(Settings);
  click("Show Log");
  await new Promise((done) => setTimeout(done));
  flushSync();
  const lines = () => [...document.querySelectorAll("dialog li")].map((one) => one.classList.contains("problem"));
  expect(lines()).toEqual([true, false, false]);
  document.querySelector<HTMLInputElement>("dialog input")!.click();
  flushSync();
  expect(lines()).toEqual([true]);
  click("Copy");
  await new Promise((done) => setTimeout(done));
  flushSync();
  expect(text()).toContain("Copied.");
});

test("looking for updates by hand gives an answer", async () => {
  show(Settings);
  click("Check for Updates");
  await new Promise((done) => setTimeout(done));
  flushSync();
  expect(text()).toContain("You have the newest version.");
});

test("the engine comes before the model, and Ollama is suggested", () => {
  const open = (step: number) => { location.hash = `#/setup/${step}`; dispatchEvent(new HashChangeEvent("hashchange")); flushSync(); };
  open(3);
  show(Setup);
  expect(document.querySelector("h1")?.textContent).toBe("Choose an Engine");
  const radios = [...document.querySelectorAll<HTMLInputElement>('input[name="engine"]')];
  expect(radios.map((one) => [one.value, one.checked])).toEqual([["ollama", true], ["llama-cpp", false], ["koboldcpp", false]]);
  open(4);
  expect(document.querySelector("h1")?.textContent).toBe("Choose a Model");
});
