<script lang="ts">
  import Languages from "@lucide/svelte/icons/languages";
  import { chooseLanguage, language, LANGUAGES, t, type Language } from "./language.svelte";
  import Notice from "./Notice.svelte";
  import { explainProblem } from "./ollama";
  import Select, { type Choice } from "./Select.svelte";

  // Used in the first-time setup and in Settings. The page changes at once.
  let problem = $state<[string, string] | undefined>();
  async function choose(next: string) {
    problem = undefined;
    await chooseLanguage(next as "" | Language).catch(() => { problem = explainProblem("language-disk"); });
  }
  // Under each name what it is called in the language of the page, so that nobody gets lost in a strange one.
  const choices = $derived.by((): Choice[] => {
    const names = new Intl.DisplayNames(language.now, { type: "language" });
    const all = Object.entries(LANGUAGES).map(([id, name]) => {
      const called = names.of(id) ?? "";
      const note = called.charAt(0).toLocaleUpperCase(language.now) + called.slice(1);
      return { value: id, name, note: note === name ? undefined : note, lang: id };
    });
    return [{ value: "", name: t("Same as system"), note: LANGUAGES[language.system] }, ...all];
  });
</script>

<div class="row">
  <Languages size={20} strokeWidth={1.75} aria-hidden="true" />
  <div><Select value={language.chosen} {choices} {choose} label={t("Language")} columns={2} apart /></div>
</div>
{#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}

<style>
  .row { flex-wrap: nowrap; }
  .row > div { flex: 0 1 24rem; min-width: 0; }
</style>
