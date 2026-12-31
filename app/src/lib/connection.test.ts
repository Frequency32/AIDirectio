import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import Away from "../screens/Away.svelte";
import { HOMES, sample, type Backend, type Home } from "./connection";

let shown: Record<string, unknown>;
const text = () => document.body.textContent!.replace(/\s+/g, " ");
const settle = async () => { await new Promise((done) => setTimeout(done)); flushSync(); };
const click = async (name: string) => { [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name)!.click(); await settle(); };
const show = async (backend: Backend) => { shown = mount(Away, { target: document.body, props: { real: true, backend } }); await settle(); };
afterEach(() => unmount(shown));

test("asks nobody before the click, and says who will be asked", async () => {
  const backend = sample();
  const check = vi.spyOn(backend, "check");
  await show(backend);
  expect(check).not.toHaveBeenCalled();
  expect(text()).toContain("api.ipify.org");
  await click("Check My Connection");
  expect(check).toHaveBeenCalledOnce();
  expect(text()).toContain("shares one address");
  expect(text()).toContain("100.64.3.2");
  expect(text()).not.toContain("Set Up WireGuard");
});

test("every result is explained", async () => {
  for (const home of Object.keys(HOMES) as Home[]) {
    await show(sample(home));
    await click("Check My Connection");
    expect(text()).toContain(HOMES[home].title);
    expect(text().includes("Show the Details")).toBe(home !== "offline" && home !== "vpn");
    unmount(shown);
  }
  await show(sample());
});

test("without the router's answer, the user can type its address", async () => {
  const backend = sample("unsure");
  await show(backend);
  await click("Check My Connection");
  const compare = vi.spyOn(backend, "compare").mockRejectedValueOnce("bad");
  const field = document.querySelector<HTMLInputElement>("#router")!;
  const send = async (value: string) => {
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector("form")!.requestSubmit();
    await settle();
  };
  await send("hello");
  expect(text()).toContain("That isn't an IPv4 address");
  await send(" 203.0.113.7 ");
  expect(compare).toHaveBeenLastCalledWith("203.0.113.7", "203.0.113.7");
  expect(text()).toContain("Your home has its own internet address");
});
