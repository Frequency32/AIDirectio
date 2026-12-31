import { flushSync, mount, unmount } from "svelte";
import { expect, test } from "vitest";
import App from "./App.svelte";
import { explain } from "./lib/computer";
import { SCREENS } from "./lib/nav.svelte";
import { explainProblem, PROBLEMS } from "./lib/ollama";
import { HOMES } from "./lib/connection";
import { headline, judge } from "./lib/security";
import { reports } from "./lib/sample";
import { wrongWords } from "./lib/titles";
import installSource from "./lib/OllamaInstall.svelte?raw";
import enginesSource from "./lib/Engines.svelte?raw";
import addSource from "./lib/AddModel.svelte?raw";
import { purposes } from "./lib/models";
import modelSource from "./lib/ModelList.svelte?raw";
import chatSource from "./screens/Chat.svelte?raw";
import tailscaleSource from "./lib/Tailscale.svelte?raw";
import devicesSource from "./screens/Devices.svelte?raw";
import awaySource from "./screens/Away.svelte?raw";
import newSource from "./lib/NewVersion.svelte?raw";
import updateSource from "./lib/Update.svelte?raw";
import securitySource from "./lib/security.ts?raw";
import dashboardSource from "./screens/Dashboard.svelte?raw";

const TITLES = "h1, h2, h3, button, .button, nav a, .preview a, legend, dt, thead th, tbody th, figcaption, .steps .name, .tag, .stop strong";

test("the rule itself", () => {
  for (const good of ["Choose the Engine", "Away from Home", "What Is It For", "First-Time Setup", "Yes, Allow It", "llama.cpp", "Remove Ollama…", "Memory (GB)"]) expect(wrongWords(good)).toEqual([]);
  expect(wrongWords("Choose the engine")).toEqual(["engine"]);
  expect(wrongWords("Away From Home")).toEqual(["From"]);
  expect(wrongWords("the End")).toEqual(["the"]);
});

test("every title, button and label on every screen follows it", () => {
  const wrong = new Set<string>();
  const look = () => {
    for (const one of document.querySelectorAll(TITLES)) {
      const title = one.textContent?.replace(/\s+/g, " ").trim() ?? "";
      if (wrongWords(title).length) wrong.add(title);
    }
  };
  const pages = [...SCREENS.filter((one) => one !== "setup"), ...[1, 2, 3, 4, 5].map((step) => `setup/${step}`)];
  for (const page of pages) {
    location.hash = `#/${page}`;
    dispatchEvent(new HashChangeEvent("hashchange"));
    const shown = mount(App, { target: document.body });
    flushSync();
    look();
    // Press each button once, to see what appears behind it.
    for (let i = 0; i < document.querySelectorAll("main button").length; i++) {
      document.querySelectorAll<HTMLButtonElement>("main button")[i]?.click();
      flushSync();
      look();
    }
    unmount(shown);
    document.body.innerHTML = "";
  }
  for (const title of Object.values(purposes)) if (wrongWords(title).length) wrong.add(title);
  for (const { name, report } of reports) for (const title of [name, explain(report).title]) if (wrongWords(title).length) wrong.add(title);
  const nobody = { closed: null, engines: null, network: null, devices: null, chats: { unreadable: 2 } };
  const bad = judge({ ...nobody, closed: { services: false, only_owner: false, other_ollama: true } });
  const findings = [...judge(nobody), ...bad].map((one) => ({ name: "", title: one.title, fix: one.link?.[0] }));
  for (const title of [headline(bad, false), headline([], true), headline([], false)]) if (wrongWords(title).length) wrong.add(title);
  for (const one of [...Object.values(HOMES), ...findings] as { name: string; title: string; fix?: string }[]) for (const title of [one.name, one.title, one.fix ?? ""]) if (wrongWords(title).length) wrong.add(title);
  for (const problem of [...PROBLEMS, "unknown"]) for (const title of [explainProblem(problem)![0]]) if (wrongWords(title).length) wrong.add(title);
  // The install screen exists only in the desktop app, so its text is read from the file.
  for (const [, title = ""] of (installSource + enginesSource + modelSource + addSource + chatSource + dashboardSource + awaySource + tailscaleSource + devicesSource).matchAll(/<(?:h[1-3]|button)[^>]*?(?:=> [^>]*?)?>([^<>{]+)</g)) if (wrongWords(title).length) wrong.add(title);
  for (const [, title = ""] of (installSource + enginesSource + modelSource + addSource + chatSource + dashboardSource + awaySource + tailscaleSource + devicesSource).matchAll(/title="([^"]+)"/g)) if (wrongWords(title).length) wrong.add(title);
  for (const [, title = ""] of (updateSource + newSource).matchAll(/(?:title="|<h2>|<button[^>]*?=> [^>]*>)([^"<>{]+)/g)) if (wrongWords(title).length) wrong.add(title);
  for (const [, title = ""] of securitySource.matchAll(/add\("\w+", ["`]([^"`$]+)["`]/g)) if (wrongWords(title).length) wrong.add(title);
  expect([...wrong].sort()).toEqual([]);
});
