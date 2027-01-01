import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, test } from "vitest";
import App from "./App.svelte";
import { beginLanguage, chooseLanguage, clock, language, LANGUAGES, list, many, matching, num, say, t, WORDS, type Language } from "./lib/language.svelte";

const sources = import.meta.glob(["./**/*.svelte", "./**/*.ts", "!./**/*.test.ts", "./../src-tauri/src/*.rs", "../../crates/models/src/lib.rs"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const TEXT = `"((?:[^"\\\\]|\\\\.)*)"`;
/** Every text of the app that is translated, as it stands in the code. */
function texts(): string[] {
  const found = new Set<string>();
  const add = (text = "") => found.add(JSON.parse(`"${text}"`));
  for (const [file, source] of Object.entries(sources)) {
    const rust = file.endsWith(".rs");
    if (rust) for (const [, text] of source.split("#[cfg(test)]")[0]!.matchAll(new RegExp(`(?:\\bsay\\(|good_for: )${TEXT}`, "g"))) add(text);
    else {
      for (const [, text] of source.matchAll(new RegExp(`(?<![\\w.$])[tw]\\(${TEXT}`, "g"))) add(text);
      for (const [, one, more] of source.matchAll(new RegExp(`(?<![\\w.$])many\\([^"]+?, ${TEXT}, ${TEXT}`, "g"))) { add(one); add(more); }
    }
  }
  return [...found];
}
const others = (Object.keys(LANGUAGES) as Language[]).filter((id) => id !== "en");
const signs = (text: string) => [...text.matchAll(/\{\w+\}|`[^`]+`|\*\*/g)].map(([sign]) => sign).sort().join(" ");

afterEach(async () => { await chooseLanguage(""); localStorage.clear(); });

test("every text is there in every language, with the same names and signs in it", () => {
  const all = texts();
  expect(all.length).toBeGreaterThan(500);
  for (const id of others) {
    const words = WORDS[id];
    expect(all.filter((text) => !words[text]?.trim()), `${id}: missing`).toEqual([]);
    expect(Object.keys(words).filter((text) => !all.includes(text)), `${id}: no longer used`).toEqual([]);
    expect(all.filter((text) => signs(text) !== signs(words[text]!)), `${id}: other signs`).toEqual([]);
  }
});

// AIDIter says which buttons to press on this computer. Its texts are in Android's own files.
const phones = import.meta.glob("../../android/app/src/main/res/values*/strings.xml", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
test("AIDIter calls the buttons in this window by their names", () => {
  const folders: Record<Language, string> = { en: "", de: "-de", "es-ES": "-es", "es-419": "-b+es+419", fr: "-fr", "pt-BR": "-pt-rBR", "pt-PT": "-pt", "zh-Hans": "-b+zh+Hans", "zh-Hant": "-b+zh+Hant" };
  const named = { Devices: ["scan_text", "other_code_text", "not_paired_text", "away_text", "unsaved_not_allowed", "remove_text"], "Add a Device": ["scan_text", "code_over_text", "not_paired_text"], Update: ["old_home_text"] };
  for (const [id, folder] of Object.entries(folders) as [Language, string][]) {
    const file = phones[`../../android/app/src/main/res/values${folder}/strings.xml`]!;
    for (const [button, places] of Object.entries(named)) for (const place of places) {
      const text = file.match(new RegExp(`name="${place}">([^<]*)<`))?.[1];
      expect(text, `${id} ${place}`).toContain(WORDS[id][button] ?? button);
    }
  }
});

// The website for devices is handed out by the gateway just as it is, so it has its own files.
const site = import.meta.glob("../../crates/gateway/site/*.js", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const siteFiles = import.meta.glob("../../crates/gateway/site/languages/*.js", { import: "default", eager: true }) as Record<string, Record<string, string>>;
const siteWords = (id: string): Record<string, string> => ({ ...(id === "es-419" ? siteFiles["../../crates/gateway/site/languages/es-ES.js"] : {}), ...siteFiles[`../../crates/gateway/site/languages/${id}.js`] });
test("the website for devices has every text in every language, and names this window's buttons as they are", () => {
  const all = [...new Set(Object.values(site).flatMap((source) => [...source.matchAll(new RegExp(`(?<![\\w.$])[tw]\\(${TEXT}`, "g"))].map(([, text]) => JSON.parse(`"${text}"`) as string)))];
  expect(all.length).toBeGreaterThan(100);
  for (const id of others) {
    const words = siteWords(id);
    expect(all.filter((text) => !words[text]?.trim()), `${id}: missing`).toEqual([]);
    expect(Object.keys(words).filter((text) => !all.includes(text)), `${id}: no longer used`).toEqual([]);
    expect(all.filter((text) => signs(text) !== signs(words[text]!)), `${id}: other signs`).toEqual([]);
    for (const button of ["Devices", "Add a Device", "No Camera? Type a Code Instead"]) {
      const naming = all.filter((text) => text.includes(button));
      expect(naming.length).toBeGreaterThan(0);
      for (const text of naming) expect(words[text], `${id}: ${text}`).toContain(WORDS[id][button]);
    }
    for (const text of all.filter((one) => one.includes("choose Scan the Code"))) expect(words[text], id).toContain(words["Scan the Code"]);
  }
});
test("the website for devices knows the same languages", async () => {
  const there = await (import.meta.glob("../../crates/gateway/site/language.js")["../../crates/gateway/site/language.js"]!() as Promise<{ LANGUAGES: unknown; matching: typeof matching }>);
  expect(there.LANGUAGES).toEqual(LANGUAGES);
  for (const tag of ["pt-PT", "pt", "pt-AO", "pt-BR", "es", "es-ES", "es-MX", "es-419", "de-AT", "fr-CA", "zh-CN", "zh", "zh-TW", "zh-HK", "zh-Hant-HK", "zh-Hans-HK", "en-AU", "it", ""]) expect(there.matching(tag), tag).toBe(matching(tag));
});

test("the word that confirms can be typed, and the choices differ", () => {
  for (const id of others) {
    const words = WORDS[id];
    expect(words.DELETE).toBe(words.DELETE!.trim());
    for (const [one, other] of [["Keep", "Delete…"], ["Cancel", "Delete Everything"], ["Yes, Allow It", "No, Refuse It"], ["Exit Anyway", "Keep Running"]] as const) expect(words[one], id).not.toBe(words[other]);
  }
});

test("the system's language is found", () => {
  const all = { "pt-PT": "pt-PT", pt: "pt-PT", "pt-AO": "pt-PT", "pt-BR": "pt-BR", es: "es-ES", "es-ES": "es-ES", "es-MX": "es-419", "es-419": "es-419", "de-AT": "de", "fr-CA": "fr", "zh-CN": "zh-Hans", zh: "zh-Hans", "zh-TW": "zh-Hant", "zh-Hant-HK": "zh-Hant", "zh-Hans-HK": "zh-Hans", "en-AU": "en", it: undefined, "": undefined };
  for (const [tag, id] of Object.entries(all)) expect(matching(tag), tag).toBe(id);
});

test("the choice is remembered, and nonsense counts as the system's", async () => {
  await chooseLanguage("de");
  expect([language.now, document.documentElement.lang, localStorage.getItem("language")]).toEqual(["de", "de", "de"]);
  localStorage.setItem("language", "klingon");
  await beginLanguage();
  expect([language.chosen, language.now]).toEqual(["", language.system]);
});

test("numbers, lists and sentences follow the language", async () => {
  const date = new Date(2027, 0, 1, 15, 4);
  await chooseLanguage("en");
  expect([num(1234.5, 1), list(["a", "b", "c"]), say("A.", false, "B.")]).toEqual(["1,234.5", "a, b and c", "A. B."]);
  expect(many(1, "{count} chat found", "{count} chats found")).toBe("1 chat found");
  await chooseLanguage("de");
  expect([num(1234.5, 1), list(["a", "b", "c"]), clock(date)]).toEqual(["1.234,5", "a, b und c", "15:04:00"]);
  await chooseLanguage("zh-Hans");
  expect(say("甲。", "乙。")).toBe("甲。乙。");
});

test("a value can't bring signs of ours along", () => {
  expect(t("{name} is ready", { name: "{other} **x**" })).toBe("{other} **x** is ready");
});

test("every screen shows in every language, and changes at once in Settings and in the setup", async () => {
  const shown = mount(App, { target: document.body });
  for (const page of ["settings", "setup/1"]) {
    location.hash = `#/${page}`;
    dispatchEvent(new HashChangeEvent("hashchange"));
    flushSync();
    const box = () => document.querySelector<HTMLButtonElement>("main [role=combobox]")!;
    const names = () => [...document.querySelectorAll<HTMLElement>("[role=option]")];
    for (const id of others) {
      box().click();
      flushSync();
      expect(names().slice(1).map((one) => one.querySelector("[lang]")?.textContent)).toEqual(Object.values(LANGUAGES));
      names()[Object.keys(LANGUAGES).indexOf(id) + 1]!.click();
      await new Promise((done) => setTimeout(done));
      flushSync();
      const title = page === "settings" ? "Settings" : "Your Own AI, on Your Own Computer";
      expect(document.querySelector("h1")?.textContent, id).toBe(WORDS[id][title]);
    }
  }
  await unmount(shown);
  location.hash = "";
});
