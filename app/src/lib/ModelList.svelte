<script lang="ts">
  import { list, num, say, t } from "./language.svelte";
  import { onMount } from "svelte";
  import AddModel from "./AddModel.svelte";
  import ModelProgress from "./ModelProgress.svelte";
  import Notice from "./Notice.svelte";
  import { addFoundModel, addModel, chooseModelsFolder, fits, gb, listModels, modelsFolder, purposes, removeModel, removeOwnModel, sources, useDefaultFolder, type Fit, type Folder, type Mine, type Offer, type Overview, type Shown, type Tell } from "./models";
  import { explainProblem, type Progress } from "./ollama";

  // `ready`: at least one model is here. `busy` tells the setup screen not to offer other steps meanwhile.
  let { ready = $bindable(false), busy = $bindable(false) }: { ready?: boolean; busy?: boolean } = $props();
  let all = $state.raw<Overview | null>(null);
  let folder = $state.raw<Folder | null>(null);
  // What is being worked on: a model's key, "found" or "folder".
  let working = $state<{ on: string; now: Progress | { stage: "removing" } } | null>(null);
  let removing = $state("");
  let more = $state(false);
  let moving = $state(false);
  let problem = $state<[string, string] | undefined>();
  $effect(() => { busy = working !== null; });
  $effect(() => { ready = !!all && (all.own.length > 0 || all.offers.some((one) => one.installed)); });

  const order = ["balanced", "fastest", "smartest"];
  const suggested = $derived(all?.offers.filter((one) => one.suggested).sort((a, b) => order.indexOf(a.suggested!) - order.indexOf(b.suggested!)) ?? []);
  // Installed models are always in sight.
  const rest = $derived(all?.offers.filter((one) => !one.suggested && (more || one.installed)) ?? []);
  const memory = (mib: number) => t("{size} GB", { size: num(Math.round(mib / 1024)) });
  const about = $derived.by(() => {
    const { card_mib: card, memory_mib: ram } = all?.computer ?? {};
    const parts = [card && t("{card} of memory on your graphics card", { card: memory(card) }), ram && t("{ram} of RAM", { ram: memory(ram) })].filter((one) => typeof one === "string");
    return parts.length > 0 && t("You have {parts}.", { parts: list(parts) });
  });

  async function look() {
    folder = await modelsFolder().catch(() => null);
    try {
      all = await listModels();
    } catch (error) {
      all = null;
      problem ??= explainProblem(error);
    }
  }
  async function run(on: string, first: NonNullable<typeof working>["now"], job: (tell: Tell) => Promise<unknown>) {
    working = { on, now: first };
    problem = undefined;
    removing = "";
    moving = false;
    try {
      await job((now) => (working = { on, now }));
    } catch (error) {
      problem = explainProblem(error);
    }
    await look();
    working = null;
  }
  const mine = (one: Mine) => `${one.source}/${one.name}`;
  const add = (one: Offer) => run(one.id, { stage: "downloading", bytes: 0, total: one.size }, (tell) => addModel(one.id, tell));
  const addFound = (one: Shown) => run("found", { stage: one.source === "file" ? "checking" : "downloading", bytes: 0, total: one.size }, (tell) => addFoundModel(one.number, tell));
  function again() {
    problem = undefined;
    look();
  }
  onMount(look);
</script>

{#snippet remover(key: string, remove: () => Promise<void>)}
  {#if removing === key}
    <div class="row">
      <button class="button" onclick={() => (removing = "")}>{t("Keep It")}</button>
      <button class="button risky" onclick={() => run(key, { stage: "removing" }, remove)}>{t("Delete Model")}</button>
    </div>
  {:else}
    <button class="button" disabled={working !== null} onclick={() => (removing = key)}>{t("Delete…")}</button>
  {/if}
{/snippet}

{#snippet fitting(fit: Fit)}<span class="small {fits[fit][0]}">{t(fits[fit][1])}</span>{/snippet}

{#snippet row(one: Offer)}
  {@render rowWith(one, !one.installed && !!folder && folder.free !== null && folder.free < one.size + 1e9)}
{/snippet}

{#snippet rowWith(one: Offer, full: boolean)}
  <li class="stack tight">
    <div class="row apart">
      <div>
        <strong>{one.name}</strong>{#if one.suggested} <span class="tag small">{t(purposes[one.suggested])}</span>{/if}<br />
        {t(one.good_for)}<br />
        <span class="small soft">{t("From {maker} · {license} · {size}", { maker: one.maker, license: one.license, size: gb(one.size) })}</span><br />
        {@render fitting(one.fit)}{#if full}<br /><span class="small look">{t("Not enough free space in your folder for models")}</span>{/if}
      </div>
      {#if working?.on === one.id}<span></span>
      {:else if one.installed}{@render remover(one.id, () => removeModel(one.id))}
      {:else}<button class={["button", { main: one.suggested === "balanced" }]} disabled={working !== null || full || one.fit === "too-big"} onclick={() => add(one)}>{t("Download")}</button>{/if}
    </div>
    {#if working?.on === one.id}<ModelProgress now={working.now} />
    {:else if one.installed}<span class="small private">{t("On this computer")}</span>{/if}
  </li>
{/snippet}

<div class="stack" aria-live="polite">
  {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
  {#if all}
    <p>{say(about, suggested.length ? t("These models suit it best.") : t("That's too little for the models on our list."))}</p>
    <ul class="list">{#each suggested as one (one.id)}{@render row(one)}{/each}</ul>
    {#if rest.length}
      <h3>{more ? t("All Other Models") : t("Also on This Computer")}</h3>
      <ul class="list">{#each rest as one (one.id)}{@render row(one)}{/each}</ul>
    {/if}
    <div><button class="button" aria-expanded={more} onclick={() => (more = !more)}>{more ? t("Show Fewer Models") : t("Show All {count} Models", { count: all.offers.length })}</button></div>

    {#if all.own.length}
      <h3>{t("Models You Added")}</h3>
      <ul class="list">
        {#each all.own as one (mine(one))}
          <li class="stack tight">
            <div class="row apart">
              <div class="long">
                <strong>{one.name}</strong> <span class="tag warn small">{t("Not Checked by AIDirectio")}</span><br />
                <span class="small soft">{t("From {source} · {size}", { source: t(sources[one.source]), size: gb(one.size) })}</span><br />
                {@render fitting(one.fit)}
              </div>
              {#if working?.on === mine(one)}<span></span>{:else}{@render remover(mine(one), () => removeOwnModel(one.source, one.name))}{/if}
            </div>
            {#if working?.on === mine(one)}<ModelProgress now={working.now} />{/if}
          </li>
        {/each}
      </ul>
    {/if}

    <hr />
    <h3>{t("Add Another Model")}</h3>
    {#if working?.on === "found"}<ModelProgress now={working.now} />{/if}
    <AddModel add={addFound} disabled={working !== null} />
  {:else if problem}
    <div><button class="button" disabled={working !== null} onclick={again}>{t("Try Again")}</button></div>
  {:else}
    <p>{t("Looking at which models suit your computer.")}</p>
  {/if}

  {#if folder}
    <hr />
    <h3>{t("Folder for Models")}</h3>
    <p class="long"><code>{folder.path}</code>{#if folder.here && folder.free !== null}<br /><span class="small soft">{t("{free} free on this drive", { free: gb(folder.free) })}</span>{/if}</p>
    {#if working?.on === "folder"}
      <ModelProgress now={working.now} />
    {:else if moving}
      <p>{t("Choose a folder on a drive that is always connected, but not in your home folder: Ollama can't look in there, and that keeps your files safe. Your models move along, and your system asks for your password.")}</p>
      <div class="row">
        <button class="button" onclick={() => (moving = false)}>{t("Cancel")}</button>
        {#if folder.chosen}<button class="button" onclick={() => run("folder", { stage: "installing" }, useDefaultFolder)}>{t("Use the Usual Folder")}</button>{/if}
        <button class="button" onclick={() => run("folder", { stage: "installing" }, chooseModelsFolder)}>{t("Choose a Folder…")}</button>
      </div>
    {:else}
      <div><button class="button" disabled={working !== null} onclick={() => (moving = true)}>{t("Change the Folder…")}</button></div>
    {/if}
  {/if}
</div>

<style>
  .long { overflow-wrap: anywhere; min-width: 0; }
</style>
