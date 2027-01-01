<script lang="ts">
  import { list, num, say, t, w } from "./language.svelte";
  import { onMount } from "svelte";
  import Rich from "./Rich.svelte";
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
  const gb = (bytes: number) => num(bytes / 1e9, 1);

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

<h2>{present ? t("Ollama Is Installed") : t("Install Ollama")}</h2>
<div class="stack" aria-live="polite">
  {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}

  {#if working?.stage === "downloading"}
    <div class="stack tight">
      <span class="row apart"><span>{t("Downloading Ollama from its official source")}</span><span class="number soft">{t("{bytes} of {total} GB", { bytes: gb(working.bytes), total: gb(Math.max(working.total, 1e8)) })}</span></span>
      <progress value={working.bytes} max={working.total} aria-label={t("Download progress")}></progress>
    </div>
    <p class="soft">{t("Next, your system asks for your password.")}</p>
    <div><button class="button" onclick={() => cancelInstall()}>{t("Stop")}</button></div>
  {:else if working?.stage === "installing"}
    <p>{t("The download is genuine. Type your password in the window that opens. Installing then takes up to a minute.")}</p>
    <progress aria-label={t("Installing")}></progress>
  {:else if working}
    <p>{t("Type your password in the window that opens.")}</p>
    <progress aria-label={t("Removing")}></progress>
  {:else if present}
    {#if outdated}<p class="soft">{t("Version {version}. It can be used after the update above.", { version: present })}</p>
    {:else}<Notice tone="private" title={t("Ready, and Closed Off")} text={t("Version {version}. It has no internet and no home network, and only AIDirectio's gateway may use it. It starts when needed and stops after 10 quiet minutes.", { version: present })} />{/if}
    {#if asking}
      <p>{say(t("Remove Ollama?"), others.length > 0 && t("Without it, these can't work and are removed too: {others}.", { others: list(others) }), t("Your system asks for your password."))}</p>
      <div class="row">
        <button class="button" onclick={() => (asking = false)}>{t("Keep It")}</button>
        <button class="button risky" onclick={() => remove(false)}>{t("Remove, but Keep Models")}</button>
        <button class="button risky" onclick={() => remove(true)}>{t("Remove with All Models")}</button>
      </div>
    {:else}<div class="row">
      {#if tune && !outdated}<button class="button" onclick={tune}>{t("Advanced Options")}</button>{/if}
      <button class="button" onclick={() => (asking = true)}>{t("Remove Ollama…")}</button></div>{/if}
  {:else}
    <p>{t("Ollama is the program that runs the AI. AIDirectio downloads 1.8 GB, checks that it's genuine, then asks for your password.")}</p>
    <h3>{t("What Changes on Your Computer")}</h3>
    <ul class="stack tight">
      <li><Rich text={w("Programs go into `/opt/aidirectio` (2.8 GB).")} /></li>
      <li><Rich text={w("Models will go into `/var/lib/aidirectio`.")} /></li>
      <li>{t("Two system users are added. Nobody can log in as them, and they can't read your files.")}</li>
      <li>{t("Five small service files start Ollama and its gateway when they're needed.")}</li>
    </ul>
    <p>{t("Your firewall, your graphics driver and any Ollama you installed yourself stay as they are. You can remove everything again here.")}</p>
    <div><button class="button main" onclick={install}>{t("Download and Install")}</button></div>
  {/if}
</div>
