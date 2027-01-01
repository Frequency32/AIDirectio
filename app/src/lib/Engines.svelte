<script lang="ts">
  import { num, say, t } from "./language.svelte";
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
  const gb = (bytes: number) => num(bytes / 1e9, 1);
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
  const status = (one: Engine) => (!one.version ? t("Not Installed") : one.chosen ? t("In Use") : t("Installed"));
</script>

{#if !working && !ollamaBusy}<Update {updates} ended={look} />{/if}
<fieldset class="stack tight" disabled={busy}>
  <legend>{t("Engine")}</legend>
  {#each Object.entries(ENGINES) as [id, { name, good }]}
    <label class="choice">
      <input type="radio" name="engine" value={id} bind:group={picked} onchange={() => { asking = false; problem = undefined; }} />
      <span><strong>{name}</strong>{#if id === "ollama"} <span class="tag small">{t("Suggested")}</span>{/if}<br />{t(good)}</span>
      {#if byId.has(id)}<span class={["small", "end", byId.get(id)!.chosen && byId.get(id)!.version ? "private" : "soft"]}>{status(byId.get(id)!)}</span>{/if}
    </label>
  {/each}
</fieldset>

<!-- What is installed is looked at anew after an update. -->
{#if !updates.working}
{#if picked === "ollama" || !ready}
  {#if picked !== "ollama"}<Notice tone="look" title={t("Ollama Comes First")} text={t("It looks after the models that {name} uses, so it has to be installed too. After that, you can add {name} here.", { name: about.name })} />{/if}
  {#if real}<OllamaInstall bind:version bind:busy={ollamaBusy} {others} {tune} />{:else}<p class="soft">{t("Installing works only in the desktop app.")}</p>{/if}
{:else if one}
  <h2>{one.version ? t("{name} Is Installed", { name: about.name }) : t("Add {name}", { name: about.name })}</h2>
{/if}
{#if ready && one}
  <div class="stack" aria-live="polite">
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if working?.stage === "downloading"}
      <div class="stack tight">
        <span class="row apart"><span>{t("Downloading {name} from its official source", { name: about.name })}</span><span class="number soft">{t("{bytes} of {total} GB", { bytes: gb(working.bytes), total: gb(Math.max(working.total, 1e8)) })}</span></span>
        <progress value={working.bytes} max={working.total} aria-label={t("Download progress")}></progress>
      </div>
      <p class="soft">{t("Next, your system asks for your password.")}</p>
      <div><button class="button" onclick={() => cancelInstall()}>{t("Stop")}</button></div>
    {:else if working}
      <p>{say(working.stage !== "removing" && t("The download is genuine."), t("Type your password in the window that opens."), working.stage !== "removing" && t("Installing then takes up to a minute."))}</p>
      <progress aria-label={working.stage === "removing" ? t("Removing") : t("Installing")}></progress>
    {:else if !one.version && picked !== "ollama"}
      <p>{t("It uses the models you already have, without a second copy. AIDirectio downloads {download} GB, checks that it's genuine, then asks for your password. It needs {room} GB on your disk.", { download: gb(one.download), room: num(about.room, 1) })}</p>
      <p>{t("It's closed off like Ollama: no internet, no home network, and it can only read your models. Only one engine has a model in memory at a time.")}</p>
      <div><button class="button main" onclick={install}>{t("Download and Install")}</button></div>
    {:else if one.version}
      {#if one.chosen}
        <p><strong>{t("{name} answers your chats.", { name: about.name })}</strong></p>
      {:else}
        <div><button class="button main" onclick={choose}>{t("Use {name} for Chats", { name: about.name })}</button></div>
      {/if}
      {#if picked !== "ollama"}
        <p class="soft">{t("Version {version}. It starts when needed and stops after 10 quiet minutes.", { version: one.version })}</p>
        {#if picked === "koboldcpp"}<p class="soft">{t("Its very first answer can take a few minutes, because your graphics card is prepared for it once.")}</p>{/if}
        {#if asking}
          <p>{t("Remove {name}? Your models stay. Your system asks for your password.", { name: about.name })}</p>
          <div class="row">
            <button class="button" onclick={() => (asking = false)}>{t("Keep It")}</button>
            <button class="button risky" onclick={remove}>{t("Remove {name}", { name: about.name })}</button>
          </div>
        {:else}<div class="row">
          {#if tune}<button class="button" onclick={tune}>{t("Advanced Options")}</button>{/if}
          <button class="button" onclick={() => (asking = true)}>{t("Remove {name}…", { name: about.name })}</button></div>{/if}
      {/if}
    {/if}
  </div>
{/if}
{/if}

<style>
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  legend { font-weight: 650; padding: 0 0 0.5rem; }
</style>
