<script lang="ts">
  import { onMount } from "svelte";
  import { real } from "./computer";
  import { backend as usual, ENGINES, type Backend, type Engine, type EngineId } from "./engines";
  import Notice from "./Notice.svelte";
  import { cancelInstall, explainProblem, type Progress } from "./ollama";
  import OllamaInstall from "./OllamaInstall.svelte";
  import Update from "./Update.svelte";
  import { updates as shared, type Updates } from "./updates.svelte";

  // `advanced` offers the advanced options, which the first-time setup leaves out.
  // `version` is Ollama's, without which nothing works. `busy` tells the setup screen not to offer other steps meanwhile.
  let { version = $bindable(null), busy = $bindable(false), advanced = false, backend = usual, updates = shared }: { version?: string | null; busy?: boolean; advanced?: boolean; backend?: Backend; updates?: Updates } = $props();
  let engines = $state.raw<Engine[]>([]);
  let picked = $state<EngineId>("ollama");
  let working = $state<Progress | { stage: "removing" } | null>(null);
  let problem = $state<[string, string] | undefined>();
  let asking = $state(false);
  let ollamaBusy = $state(false);

  const one = $derived(engines.find((one) => one.id === picked));
  const about = $derived(ENGINES[picked]);
  const byId = $derived(new Map<string, Engine>(engines.map((one) => [one.id, one])));
  const others = $derived(engines.filter((one) => one.id !== "ollama" && one.version).map((one) => ENGINES[one.id].name));
  const ready = $derived(!real || !!version);
  const gb = (bytes: number) => (bytes / 1e9).toFixed(1);
  $effect(() => { busy = working !== null || ollamaBusy || updates.working !== null; });
  // Ollama was installed or removed below, which changes the others too.
  $effect(() => { void version; void look(); });

  async function look() {
    engines = await backend.list().catch(() => engines);
    await updates.look().catch(() => {});
  }
  onMount(async () => {
    await look();
    picked = engines.find((one) => one.chosen)?.id ?? "ollama";
  });
  async function run(first: typeof working, job: () => Promise<void>) {
    working = first;
    problem = undefined;
    asking = false;
    try {
      await job();
    } catch (error) {
      const own = ["not-starting", "disk-full"].includes(String(error)) ? `engine-${error}` : error;
      problem = explainProblem(own);
    }
    await look();
    working = null;
  }
  const install = () => run({ stage: "downloading", bytes: 0, total: 1 }, async () => {
    const id = picked;
    await backend.install(id, (progress) => (working = progress));
    await backend.choose(id);
  });
  const remove = () => run({ stage: "removing" }, () => backend.remove(picked));
  const choose = () => run(null, () => backend.choose(picked));
  const tune = $derived(advanced ? () => run(null, () => backend.tune(picked)) : undefined);
  const status = (one: Engine) => (!one.version ? "Not Installed" : one.chosen ? "In Use" : "Installed");
</script>

{#if !working && !ollamaBusy}<Update {updates} ended={look} />{/if}
<fieldset class="stack tight" disabled={busy}>
  <legend>Engine</legend>
  {#each Object.entries(ENGINES) as [id, { name, good }]}
    <label class="choice">
      <input type="radio" name="engine" value={id} bind:group={picked} onchange={() => { asking = false; problem = undefined; }} />
      <span><strong>{name}</strong>{#if id === "ollama"} <span class="tag small">Suggested</span>{/if}<br />{good}</span>
      {#if byId.has(id)}<span class={["small", "end", byId.get(id)!.chosen && byId.get(id)!.version ? "private" : "soft"]}>{status(byId.get(id)!)}</span>{/if}
    </label>
  {/each}
</fieldset>

<!-- What is installed is looked at anew after an update. -->
{#if !updates.working}
{#if picked === "ollama" || !ready}
  {#if picked !== "ollama"}<Notice tone="look" title="Ollama Comes First" text="It looks after the models that {about.name} uses, so it has to be installed too. After that, you can add {about.name} here." />{/if}
  {#if real}<OllamaInstall bind:version bind:busy={ollamaBusy} {others} {tune} />{:else}<p class="soft">Installing works only in the desktop app.</p>{/if}
{:else if one}
  <h2>{one.version ? `${about.name} Is Installed` : `Add ${about.name}`}</h2>
{/if}
{#if ready && one}
  <div class="stack" aria-live="polite">
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if working?.stage === "downloading"}
      <div class="stack tight">
        <span class="row apart"><span>Downloading {about.name} from its official source</span><span class="number soft">{gb(working.bytes)} of {gb(Math.max(working.total, 1e8))} GB</span></span>
        <progress value={working.bytes} max={working.total} aria-label="Download progress"></progress>
      </div>
      <p class="soft">Next, your system asks for your password.</p>
      <div><button class="button" onclick={() => cancelInstall()}>Stop</button></div>
    {:else if working}
      <p>{working.stage === "removing" ? "" : "The download is genuine. "}Type your password in the window that opens.{working.stage === "removing" ? "" : " Installing then takes up to a minute."}</p>
      <progress aria-label={working.stage === "removing" ? "Removing" : "Installing"}></progress>
    {:else if !one.version && picked !== "ollama"}
      <p>It uses the models you already have, without a second copy. AIDirectio downloads {gb(one.download)} GB, checks that it's genuine, then asks for your password. It needs {about.room} on your disk.</p>
      <p>It's closed off like Ollama: no internet, no home network, and it can only read your models. Only one engine has a model in memory at a time.</p>
      <div><button class="button main" onclick={install}>Download and Install</button></div>
    {:else if one.version}
      {#if one.chosen}
        <p><strong>{about.name} answers your chats.</strong></p>
      {:else}
        <div><button class="button main" onclick={choose}>Use {about.name} for Chats</button></div>
      {/if}
      {#if picked !== "ollama"}
        <p class="soft">Version {one.version}. It starts when needed and stops after 10 quiet minutes.</p>
        {#if picked === "koboldcpp"}<p class="soft">Its very first answer can take a few minutes, because your graphics card is prepared for it once.</p>{/if}
        {#if asking}
          <p>Remove {about.name}? Your models stay. Your system asks for your password.</p>
          <div class="row">
            <button class="button" onclick={() => (asking = false)}>Keep It</button>
            <button class="button risky" onclick={remove}>Remove {about.name}</button>
          </div>
        {:else}<div class="row">
          {#if tune}<button class="button" onclick={tune}>Advanced Options</button>{/if}
          <button class="button" onclick={() => (asking = true)}>Remove {about.name}…</button></div>{/if}
      {/if}
    {/if}
  </div>
{/if}
{/if}

<style>
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  legend { font-weight: 650; padding: 0 0 0.5rem; }
</style>
