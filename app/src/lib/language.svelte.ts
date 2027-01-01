import { invoke } from "@tauri-apps/api/core";
import de from "../languages/de.json";
import es419 from "../languages/es-419.json";
import esES from "../languages/es-ES.json";
import fr from "../languages/fr.json";
import ptBR from "../languages/pt-BR.json";
import ptPT from "../languages/pt-PT.json";
import zhHans from "../languages/zh-Hans.json";
import zhHant from "../languages/zh-Hant.json";
import { real } from "./computer";

// The English text in the code is also its name in `src/languages`. What a file lacks is shown in English.
// `app/src-tauri/src/language.rs` uses the same files and rules for the system's windows; change both together.

/** Each language under its own name, so that everybody finds theirs. */
export const LANGUAGES = {
  en: "English",
  de: "Deutsch",
  "es-ES": "Español (España)",
  "es-419": "Español (Latinoamérica)",
  fr: "Français",
  "pt-BR": "Português (Brasil)",
  "pt-PT": "Português (Portugal)",
  "zh-Hans": "简体中文",
  "zh-Hant": "繁體中文",
} as const;
export type Language = keyof typeof LANGUAGES;
export type Values = Record<string, string | number>;

type Words = Record<string, string>;
/** Latin American Spanish has only what differs from Spain's. */
export const WORDS: Record<Language, Words> = {
  en: {}, de, "es-ES": esES, "es-419": { ...(esES as Words), ...(es419 as Words) }, fr, "pt-BR": ptBR, "pt-PT": ptPT, "zh-Hans": zhHans, "zh-Hant": zhHant,
};
const known = (id: unknown): id is Language => typeof id === "string" && Object.hasOwn(LANGUAGES, id);

/** The language here for a name such as `pt_BR.UTF-8` or `zh-TW`, or nothing. */
export function matching(tag: string): Language | undefined {
  const [base = "", ...rest] = tag.toLowerCase().replace(/[.@].*/, "").split(/[-_]/);
  if (base === "pt") return rest.includes("br") ? "pt-BR" : "pt-PT";
  if (base === "es") return !rest.length || rest.includes("es") ? "es-ES" : "es-419";
  if (base === "zh") return !rest.includes("hans") && ["hant", "tw", "hk", "mo"].some((one) => rest.includes(one)) ? "zh-Hant" : "zh-Hans";
  return base === "en" || base === "de" || base === "fr" ? base : undefined;
}

/** `chosen` is empty while it follows the system. */
const state = $state<{ chosen: "" | Language; system: Language }>({ chosen: "", system: "en" });
const now = () => state.chosen || state.system;
export const language = {
  get now() { return now(); },
  get chosen() { return state.chosen; },
  get system() { return state.system; },
};

function use(chosen: unknown) {
  state.chosen = known(chosen) ? chosen : "";
  // Tells the page which letters to use, and a screen reader how to speak.
  document.documentElement.lang = now();
}
/** Finds out the language. The page is shown only afterwards. */
export async function beginLanguage() {
  if (real) {
    const kept = await invoke<{ chosen: string; system: string }>("language").catch(() => ({ chosen: "", system: "en" }));
    state.system = known(kept.system) ? kept.system : "en";
    use(kept.chosen);
  } else {
    state.system = navigator.languages.map(matching).find((one) => one) ?? "en";
    try { use(localStorage.getItem("language")); } catch { use(""); }
  }
  // Another window of the app changed it.
  addEventListener("storage", (event) => { if (event.key === "language") use(event.newValue); });
}
/** Changes it at once. Throws, and changes nothing, if it can't be remembered. */
export async function chooseLanguage(next: "" | Language) {
  const before = state.chosen;
  use(next);
  try {
    if (real) await invoke("choose_language", { language: next });
  } catch (error) {
    use(before);
    throw error;
  }
  // For the other windows, and for the design preview.
  try { localStorage.setItem("language", next); } catch { /* Then they change when they are opened again. */ }
}

/** Marks a text that `t` gets later. */
export const w = (text: string) => text;
export const translated = (text: string) => WORDS[now()][text] ?? text;
export const fill = (text: string, values: Values = {}) => text.replace(/\{(\w+)\}/g, (all, name: string) => String(values[name] ?? all));
/** The text in the chosen language. It is a function of the state, so the page changes with it. */
export const t = (text: string, values?: Values) => fill(translated(text), values);
/** Picks the text for one or for more. All our languages get along with two forms. */
export function many(count: number, one: string, more: string, values: Values = {}) {
  const form = new Intl.PluralRules(now()).select(count) === "one" ? one : more;
  return t(form, { count: num(count), ...values });
}
/** Sentences one after the other. Chinese has no spaces between them. */
export const say = (...sentences: (string | false | null | undefined)[]) => sentences.filter(Boolean).join(now().startsWith("zh") ? "" : " ");
/** Dates and numbers follow the user's region, if it speaks the chosen language. */
const region = () => (matching(navigator.language) === now() ? navigator.language : now());
export const num = (value: number, digits = 0) => value.toLocaleString(region(), { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const clock = (date: Date) => date.toLocaleTimeString(region());
export const dates = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(region(), options);
/** "A, B and C" */
export const list = (names: string[], type: "conjunction" | "disjunction" = "conjunction") => new Intl.ListFormat(now() === "en" ? "en-GB" : now(), { type }).format(names);
