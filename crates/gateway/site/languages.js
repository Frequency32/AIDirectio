// The list of languages, and the button that opens it.
import { chooseLanguage, choice, LANGUAGES, spoken, system, t } from "./language.js";
import { button, pick, sign } from "./parts.js";

/** What a language is called in the one of the page, so that nobody gets lost in a strange one. */
function called(id) {
  let name;
  try { name = new Intl.DisplayNames(spoken(), { type: "language" }).of(id); } catch { return undefined; }
  name = name.charAt(0).toLocaleUpperCase(spoken()) + name.slice(1);
  return name === LANGUAGES[id] ? undefined : name;
}

/** `again` draws the page in the new language. `later` says why that has to wait, or nothing. */
export function pickLanguage(again, later = () => "") {
  const all = Object.entries(LANGUAGES).map(([value, name]) => ({ value, name, note: called(value), lang: value }));
  const box = pick(t("Language"), [{ value: "", name: t("Same as this device"), note: LANGUAGES[system] }, ...all], choice(), async (next) => {
    const wait = later();
    if (wait) return wait;
    await chooseLanguage(next);
    again();
  });
  box.classList.add("languages");
}

/** Shows the language by its own name: whoever needs it can't read the others. */
export function languageButton(again) {
  const one = button(LANGUAGES[spoken()], () => pickLanguage(again), { className: "quiet speak", ariaLabel: `${t("Language")}: ${LANGUAGES[spoken()]}` });
  one.prepend(sign("language"));
  return one;
}
