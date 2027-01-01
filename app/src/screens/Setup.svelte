<script lang="ts">
  import { t, w } from "../lib/language.svelte";
  import Check from "@lucide/svelte/icons/check";
  import { untrack } from "svelte";
  import { nav } from "../lib/nav.svelte";
  import House from "../lib/House.svelte";
  import Language from "../lib/Language.svelte";
  import Notice from "../lib/Notice.svelte";
  import Engines from "../lib/Engines.svelte";
  import Preview from "../lib/Preview.svelte";
  import { checkComputer, explain, gigabytes, openGuide, real, type Report } from "../lib/computer";
  import ModelList from "../lib/ModelList.svelte";
  import { gb } from "../lib/models";
  import { models, reports } from "../lib/sample";

  const steps = [w("Welcome"), w("Your Computer"), w("Choose an Engine"), w("Choose a Model"), w("Try It")];
  const step = $derived(Math.min(5, Math.max(1, Number(nav.now.step) || 1)));
  let sample = $state.raw(reports[0]!);
  let found = $state.raw<Report | null>(null);
  let checking = $state(false);
  let problem = $state("");
  const report = $derived(real ? found : sample.report);
  const result = $derived(report && explain(report));
  let installed = $state<string | null>(null);
  let busy = $state(false);
  let hasModel = $state(false);
  let answer = $state(false);

  async function check() {
    if (!real || checking) return;
    checking = true;
    problem = "";
    try {
      found = await checkComputer();
    } catch {
      found = null;
      problem = t("The check stopped unexpectedly. Nothing was changed.");
    }
    checking = false;
  }
  async function guide() {
    if (!report?.guide) return;
    problem = "";
    if (!real || !(await openGuide(report.guide).catch(() => false))) problem = real ? t("Your web browser didn't open.") : t("The guide opens only in the desktop app.");
  }
  // Look once when this step opens; after that, only when asked.
  $effect(() => {
    if (step === 2 && !untrack(() => found)) untrack(check);
  });
</script>

<div class="wizard stack">
  <ol class="steps small" aria-label={t("Setup steps")}>
    {#each steps as name, i}
      <li class={{ done: i + 1 < step }} aria-current={i + 1 === step ? "step" : undefined}>
        <span class="dot">{#if i + 1 < step}<Check size={14} aria-label={t("Done")} />{:else}{i + 1}{/if}</span> <span class="name">{t(name)}</span>
      </li>
    {/each}
  </ol>

  {#key step}
  <section class="card stack arrive">
    {#if step === 1}
      <Language />
      <House size={128} />
      <h1>{t("Your Own AI, on Your Own Computer")}</h1>
      <p>{t("We'll check this computer, suggest an AI that suits it, and install it. You can reach it from your phone later.")}</p>
      <ul class="stack tight promises">
        <li>{t("Your chats stay on this computer.")}</li>
        <li>{t("There's no account and no tracking.")}</li>
        <li>{t("We ask before every change to your system.")}</li>
      </ul>
    {:else if step === 2}
      <h1>{t("What Your Computer Can Run")}</h1>
      <div class="stack" aria-live="polite" aria-busy={checking}>
        {#if checking}
          <p>{t("Looking at your computer. This usually takes a few seconds.")}</p>
        {:else if report && result}
          <Notice tone={result.tone} title={result.title} text={result.text} />
          {#if result.steps.length}
            <div class="stack tight">
              <h3>{t("How to Fix It")}</h3>
              {#if result.steps.some((one) => typeof one !== "string")}<p class="soft">{t("Type the commands in a terminal, one at a time. AIDirectio never changes a driver by itself.")}</p>{/if}
              <ol class="fix stack tight">
                {#each result.steps as one}<li>{#if typeof one === "string"}{one}{:else}<code>{one.command}</code>{/if}</li>{/each}
              </ol>
            </div>
          {/if}
          <dl>
            <div><dt>{t("System")}</dt><dd>{report.system.name}</dd></div>
            <div><dt>{t("Processor")}</dt><dd>{report.system.processor ?? t("Unknown")}</dd></div>
            <div><dt>{t("Memory")}</dt><dd>{gigabytes(report.system.memory_mib)}</dd></div>
            <div><dt>{t("Free Disk Space")}</dt><dd>{gigabytes(report.system.disk_free_mib)}</dd></div>
          </dl>
        {/if}
        {#if problem}<p>{problem}</p>{/if}
      </div>
      <div class="row">
        <button class="button" disabled={checking} onclick={check}>{t("Check Again")}</button>
        {#if !checking && report?.guide}<button class="button" onclick={guide}>{t("Open the Official Guide")}</button>{/if}
      </div>
      {#if !real}<Preview options={reports} bind:chosen={sample} />{/if}
    {:else if step === 3}
      <h1>{t("Choose an Engine")}</h1>
      <p>{t("The engine is the program that runs your AI. Ollama suits almost everyone.")}</p>
      <Engines bind:version={installed} bind:busy />
    {:else if step === 4}
      <h1>{t("Choose a Model")}</h1>
      <p>{t("The model is the AI you talk to. Bigger ones know more but answer more slowly.")}</p>
      {#if real}<ModelList bind:ready={hasModel} bind:busy />{:else}
      <fieldset class="stack tight">
        <legend>{t("Model")}</legend>
        {#each models as one}
          <label class="choice">
            <input type="radio" name="model" value={one.id} checked={one.id === "a"} />
            <span><strong>{one.name}</strong>{#if one.id === "a"} <span class="tag small">{t("Suggested")}</span>{/if}<br />{t(one.good)}</span>
            <span class="small end">{gb(one.size)}<br /><span class={one.fit}>{t(one.fitText)}</span></span>
          </label>
        {/each}
      </fieldset>
      {/if}
    {:else if real}
      <h1>{t("Say Hello")}</h1>
      <p>{t("Everything is ready. Your chats are encrypted on this computer, and the key goes into your system's password store. Your system may ask you to unlock it.")}</p>
      <a class="button main start" href="#/chat/hello">{t("Write “Hello, Who Are You?”")}</a>
    {:else}
      <h1>{t("Say Hello")}</h1>
      <p>{t("Everything is installed. Send a first message to check that it works.")}</p>
      {#if answer}
        <Notice tone="private" title={t("It Works")} text={t("“Hello! I'm running on your own computer, so this chat never left it.”")} />
      {:else}
        <button class="button main start" onclick={() => (answer = true)}>{t("Send “Hello, Who Are You?”")}</button>
      {/if}
    {/if}
  </section>
  {/key}

  <div class="row apart">
    {#if step > 1 && !busy}<a class="button" href="#/setup/{step - 1}">{t("Back")}</a>{:else}<span></span>{/if}
    {#if step === 3 && real && !installed}
      <button class="button" disabled>{t("Choose a Model")}</button>
    {:else if step === 4 && real && !hasModel}
      <button class="button" disabled>{t("Continue")}</button>
    {:else if step < 5 && !busy}
      <a class="button main" href="#/setup/{step + 1}">{[t("Check My Computer"), t("Choose an Engine"), t("Choose a Model"), t("Continue")][step - 1]}</a>
    {:else if step === 5}
      <div class="row"><a class="button" href="#/chat">{t("Start Chatting")}</a><a class="button" href="#/away">{t("Set Up My Phone")}</a></div>
    {/if}
  </div>
</div>

<style>
  .wizard { max-width: 48rem; margin: 0 auto; gap: 1.75rem; }
  section { padding: 2.25rem; gap: 1.25rem; }
  .steps { display: flex; justify-content: space-between; gap: 0.75rem; list-style: none; padding: 0; color: var(--soft); }
  .steps li { display: flex; align-items: center; gap: 0.625rem; }
  .steps [aria-current] { color: var(--ink); font-weight: 650; }
  .dot { display: grid; place-items: center; width: 1.875rem; height: 1.875rem; border: 1px solid var(--edge); border-radius: 50%; font-variant-numeric: tabular-nums; }
  .done .dot { border-color: var(--brass); color: var(--brass); }
  [aria-current] .dot { border-color: transparent; background: linear-gradient(var(--act), var(--act-deep)) border-box; color: var(--on-act); }
  .promises { list-style: none; padding: 0; gap: 0; }
  .promises li { padding: 0.75rem 0; border-top: 1px solid var(--line); }
  dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 1rem; padding-top: 1rem; border-top: 1px solid var(--line); }
  dt { color: var(--soft); font-size: 0.875rem; } dd { font-weight: 600; }
  .fix { padding-left: 1.5rem; }
  code { display: inline-block; max-width: 100%; padding: 0.3125rem 0.75rem; border-radius: 0.5rem; background: var(--sunken); user-select: all; }
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  legend { font-weight: 650; padding: 0 0 0.5rem; }
  .start { justify-self: start; }
  @media (max-width: 700px) { .steps .name { display: none; } }
</style>
