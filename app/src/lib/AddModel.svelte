<script lang="ts">
  import { many, say, t, w } from "./language.svelte";
  import Notice from "./Notice.svelte";
  import { chooseModelFile, fits, gb, huggingFaceVersions, lookUpOllama, searchHuggingFace, type Repo, type Shown, type Source } from "./models";
  import { explainProblem } from "./ollama";

  // `add` is called only after the user has confirmed.
  let { add, disabled }: { add: (one: Shown) => void; disabled: boolean } = $props();
  const places: [Source, string][] = [["ollama", "Ollama"], ["hugging-face", "Hugging Face"], ["file", w("File on This Computer")]];
  let place = $state<Source>("ollama");
  let typed = $state("");
  let repos = $state.raw<Repo[] | null>(null);
  let repo = $state("");
  let found = $state.raw<Shown[]>([]);
  let asking = $state<number | null>(null);
  let looking = $state(false);
  let problem = $state<[string, string] | undefined>();
  // Of many versions, the biggest that fits the card is usually the best.
  const best = $derived(found.length > 1 ? found.findLast((one) => one.fit === "card")?.number : undefined);

  function clear() {
    repos = null;
    repo = "";
    found = [];
    asking = null;
    problem = undefined;
  }
  function go(to: Source) {
    place = to;
    typed = "";
    clear();
  }
  async function look(job: () => Promise<void>) {
    if (looking) return;
    looking = true;
    problem = undefined;
    asking = null;
    try {
      await job();
    } catch (error) {
      problem = explainProblem(error);
    }
    looking = false;
  }
  function search(event: SubmitEvent) {
    event.preventDefault();
    if (!typed.trim()) return;
    clear();
    look(async () => {
      if (place === "ollama") found = await lookUpOllama(typed);
      else repos = await searchHuggingFace(typed);
    });
  }
  const versions = (id: string) => look(async () => {
    found = await huggingFaceVersions(id);
    repo = id;
  });
  const file = () => { clear(); look(async () => { found = await chooseModelFile(); }); };
  function confirm(one: Shown) {
    clear();
    add(one);
  }
</script>

<div class="stack">
  <div class="row" role="group" aria-label={t("Where the model comes from")}>
    {#each places as [id, name]}
      <button class={["button", { chosen: place === id }]} aria-pressed={place === id} onclick={() => go(id)}>{t(name)}</button>
    {/each}
  </div>

  {#if place === "file"}
    <p>{t("Choose a model file that ends in .gguf. AIDirectio copies it, and your file stays as it is.")}</p>
    <div><button class="button" disabled={disabled || looking} onclick={file}>{t("Choose a File…")}</button></div>
  {:else}
    <form class="stack tight" onsubmit={search}>
      <label for="model-search">{place === "ollama" ? t("Name of the model") : t("Name, words or link")}</label>
      <div class="row nowrap">
        <input id="model-search" class="field" autocomplete="off" spellcheck="false" maxlength="200" placeholder={place === "ollama" ? "qwen3.5:9b" : "qwen3.5 9b"} bind:value={typed} />
        <button class="button" disabled={looking || !typed.trim()}>{place === "ollama" ? t("Look Up") : t("Search")}</button>
      </div>
      <span class="small soft">{say(place === "ollama" ? t("You find the names at ollama.com/library.") : t("Only models that need no account are shown."), t("{name} sees what you ask for, but only when you press the button.", { name: place === "ollama" ? "Ollama" : "Hugging Face" }))}</span>
    </form>
  {/if}

  <div class="stack" aria-live="polite">
    {#if looking}<p>{place === "file" ? t("Waiting for your choice.") : t("Looking.")}</p>{/if}
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if repos && !found.length}
      {#if repos.length}
        <ul class="list">
          {#each repos as one}
            <li class="row apart">
              <span class="long"><strong>{one.id}</strong>{#if one.downloads}<br /><span class="small soft">{many(one.downloads, "{count} download last month", "{count} downloads last month")}</span>{/if}</span>
              <button class="button" disabled={looking} onclick={() => versions(one.id)}>{t("Show Versions")}</button>
            </li>
          {/each}
        </ul>
      {:else}<p>{t("Nothing was found. Try fewer words.")}</p>{/if}
    {/if}
    {#if found.length}
      {#if repo}
        <div class="row apart"><h3 class="long">{t("Versions of {repo}", { repo })}</h3><button class="button" onclick={() => { found = []; asking = null; }}>{t("Back to the Results")}</button></div>
        <p class="small soft">{t("Smaller versions are faster but less exact.")}</p>
      {/if}
      <ul class="list">
        {#each found as one (one.number)}
          <li class="stack tight">
            <div class="row apart">
              <span class="long">
                <strong>{one.title}</strong>{#if one.number === best} <span class="tag small">{t("Fits Best")}</span>{/if}<br />
                <span class="small soft">{gb(one.size)}{#if one.license} · {t("License: {license}", { license: one.license })}{/if}</span><br />
                <span class="small {fits[one.fit][0]}">{t(fits[one.fit][1])}</span>
                {#if one.listed}<br /><span class="small private">{t("This is {listed} from our own list, so it's checked.", { listed: one.listed })}</span>{/if}
              </span>
              {#if asking !== one.number}
                <button class="button" disabled={disabled || one.fit === "too-big"} onclick={() => (one.listed ? confirm(one) : (asking = one.number))}>{t("Add…")}</button>
              {/if}
            </div>
            {#if asking === one.number}
              <Notice tone="look" title={t("Not Checked by AIDirectio")} text={say(t("Nobody here has looked at this model."), one.source === "file" ? t("We can't tell where the file comes from.") : t("We make sure that the download isn't changed on the way, but not that its maker is honest."), t("Ollama keeps it away from the internet and your files, but its answers could be wrong or harmful. Add it only if you trust its maker."))}>
                <button class="button" onclick={() => (asking = null)}>{t("Cancel")}</button>
                <button class="button" {disabled} onclick={() => confirm(one)}>{t("Add It Anyway")}</button>
              </Notice>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .chosen { border-color: var(--brass); box-shadow: inset 0 0 0 1px var(--brass); }
  .nowrap { flex-wrap: nowrap; } .nowrap .button { flex: none; }
  .long { overflow-wrap: anywhere; min-width: 0; flex: 1 1 16rem; }
</style>
