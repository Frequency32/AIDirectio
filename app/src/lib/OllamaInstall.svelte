<script lang="ts">
  import { onMount } from "svelte";
  import Notice from "./Notice.svelte";
  import { cancelInstall, explainProblem, installOllama, ollamaOutdated, ollamaVersion, removeOllama, type Progress } from "./ollama";

  // `busy` tells the setup screen not to offer other steps meanwhile.
  // `others` are engines that need Ollama and go with it.
  let { version = $bindable(null), busy = $bindable(false), others = [], tune }: { version?: string | null; busy?: boolean; others?: string[]; tune?: () => void } = $props();
  let working = $state<Progress | { stage: "removing" } | null>(null);
  let problem = $state<[string, string] | undefined>();
  let asking = $state(false);
  let outdated = $state(false);
  let present = $state<string | null>(null);
  $effect(() => { busy = working !== null; });
  const gb = (bytes: number) => (bytes / 1e9).toFixed(1);

  async function look() {
    outdated = await ollamaOutdated().catch(() => false);
    // An outdated one can't be used for the next step yet.
    present = await ollamaVersion().catch(() => null);
    version = outdated ? null : present;
  }
  async function run(first: typeof working, job: () => Promise<void>) {
    working = first;
    problem = undefined;
    asking = false;
    try {
      await job();
    } catch (error) {
      problem = explainProblem(error);
    }
    await look();
    working = null;
  }
  const install = () => run({ stage: "downloading", bytes: 0, total: 1 }, () => installOllama((progress) => (working = progress)));
  const remove = (models: boolean) => run({ stage: "removing" }, () => removeOllama(models));
  onMount(look);
</script>

<h2>{present ? "Ollama Is Installed" : "Install Ollama"}</h2>
<div class="stack" aria-live="polite">
  {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}

  {#if working?.stage === "downloading"}
    <div class="stack tight">
      <span class="row apart"><span>Downloading Ollama from its official source</span><span class="number soft">{gb(working.bytes)} of {gb(Math.max(working.total, 1e8))} GB</span></span>
      <progress value={working.bytes} max={working.total} aria-label="Download progress"></progress>
    </div>
    <p class="soft">Next, your system asks for your password.</p>
    <div><button class="button" onclick={() => cancelInstall()}>Stop</button></div>
  {:else if working?.stage === "installing"}
    <p>The download is genuine. Type your password in the window that opens. Installing then takes up to a minute.</p>
    <progress aria-label="Installing"></progress>
  {:else if working}
    <p>Type your password in the window that opens.</p>
    <progress aria-label="Removing"></progress>
  {:else if present}
    {#if outdated}<p class="soft">Version {present}. It can be used after the update above.</p>
    {:else}<Notice tone="private" title="Ready, and Closed Off" text="Version {present}. It has no internet and no home network, and only AIDirectio's gateway may use it. It starts when needed and stops after 10 quiet minutes." />{/if}
    {#if asking}
      <p>Remove Ollama?{others.length ? ` ${others.join(" and ")} can't work without it and will be removed too.` : ""} Your system asks for your password.</p>
      <div class="row">
        <button class="button" onclick={() => (asking = false)}>Keep It</button>
        <button class="button risky" onclick={() => remove(false)}>Remove, but Keep Models</button>
        <button class="button risky" onclick={() => remove(true)}>Remove with All Models</button>
      </div>
    {:else}<div class="row">
      {#if tune && !outdated}<button class="button" onclick={tune}>Advanced Options</button>{/if}
      <button class="button" onclick={() => (asking = true)}>Remove Ollama…</button></div>{/if}
  {:else}
    <p>Ollama is the program that runs the AI. AIDirectio downloads 1.8 GB, checks that it's genuine, then asks for your password.</p>
    <h3>What Changes on Your Computer</h3>
    <ul class="stack tight">
      <li>Programs go into <code>/opt/aidirectio</code> (2.8 GB).</li>
      <li>Models will go into <code>/var/lib/aidirectio</code>.</li>
      <li>Two system users are added. Nobody can log in as them, and they can't read your files.</li>
      <li>Five small service files start Ollama and its gateway when they're needed.</li>
    </ul>
    <p>Your firewall, your graphics driver and any Ollama you installed yourself stay as they are. You can remove everything again here.</p>
    <div><button class="button main" onclick={install}>Download and Install</button></div>
  {/if}
</div>
