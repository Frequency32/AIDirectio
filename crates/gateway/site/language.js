// The language of this page. The English text in the code is also its name in `languages`; what a file lacks is shown in
// English. The rules are the same as in app/src/lib/language.svelte.ts, whose tests also look at these files.

/** Each language under its own name, so that everybody finds theirs. */
export const LANGUAGES = {
  en: "English", de: "Deutsch", "es-ES": "Español (España)", "es-419": "Español (Latinoamérica)", fr: "Français",
  "pt-BR": "Português (Brasil)", "pt-PT": "Português (Portugal)", "zh-Hans": "简体中文", "zh-Hant": "繁體中文",
};
/** Only the one that is needed gets loaded. Latin American Spanish has only what differs from Spain's. */
const FILES = {
  en: [], de: [() => import("./languages/de.js")], "es-ES": [() => import("./languages/es-ES.js")],
  "es-419": [() => import("./languages/es-ES.js"), () => import("./languages/es-419.js")], fr: [() => import("./languages/fr.js")],
  "pt-BR": [() => import("./languages/pt-BR.js")], "pt-PT": [() => import("./languages/pt-PT.js")],
  "zh-Hans": [() => import("./languages/zh-Hans.js")], "zh-Hant": [() => import("./languages/zh-Hant.js")],
};

/** The language here for a name such as `pt-BR` or `zh-TW`, or nothing. */
export function matching(tag) {
  const [base, ...rest] = tag.toLowerCase().split(/[-_]/);
  if (base === "pt") return rest.includes("br") ? "pt-BR" : "pt-PT";
  if (base === "es") return !rest.length || rest.includes("es") ? "es-ES" : "es-419";
  if (base === "zh") return !rest.includes("hans") && ["hant", "tw", "hk", "mo"].some((one) => rest.includes(one)) ? "zh-Hant" : "zh-Hans";
  return ["en", "de", "fr"].includes(base) ? base : undefined;
}

/** What this device speaks. */
export const system = (navigator.languages ?? []).map(matching).find(Boolean) ?? "en";
let words = {};
let now = "en";
/** Empty while it follows the device. */
let chosen = "";
export const spoken = () => now;
export const choice = () => chosen;

async function use(next) {
  chosen = Object.hasOwn(LANGUAGES, next) ? next : "";
  const wanted = chosen || system;
  try {
    words = Object.assign({}, ...(await Promise.all(FILES[wanted].map((load) => load()))).map((file) => file.default));
    now = wanted;
  } catch {
    // Home can't be reached, and the browser hasn't kept the file.
    [words, now] = [{}, "en"];
  }
  // Tells the page which letters to use, and a screen reader how to speak.
  document.documentElement.lang = now;
}
/** Finds out the language. Nothing is shown before. */
export async function beginLanguage() {
  let kept = "";
  try { kept = localStorage.getItem("language") ?? ""; } catch { /* Then like the device. */ }
  await use(kept);
}
export async function chooseLanguage(next) {
  try { next ? localStorage.setItem("language", next) : localStorage.removeItem("language"); } catch { /* Then only until this page is closed. */ }
  await use(next);
}

/** Marks a text that `t` gets later. */
export const w = (text) => text;
export const t = (text, values = {}) => (words[text] ?? text).replace(/\{(\w+)\}/g, (all, name) => values[name] ?? all);
/** A title and what follows it, in one line. Chinese has marks of its own. */
export const joined = ([title, text]) => (now.startsWith("zh") ? `${title}。${text}` : `${title}. ${text}`);
