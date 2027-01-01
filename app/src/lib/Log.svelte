<script lang="ts">
  import { dates, t } from "./language.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { real } from "./computer";
  import Notice from "./Notice.svelte";
  import { explainProblem } from "./ollama";
  import Popup from "./Popup.svelte";

  // What happened, newest first. The page only shows it: copying and saving happen in `app/src-tauri/src/log.rs`.
  type Line = { time: number; from: string; text: string; problem: boolean };
  type Log = { about: [name: string, value: string][]; lines: Line[]; services: boolean };
  const now = 1798700000;
  const sample: Log = {
    about: [["AIDirectio", "0.4.0"], ["System", "Fedora Linux 45"], ["Memory", "31.0 GB"], ["NVIDIA Card", "GeForce RTX 4060, 8.0 GB"], ["Ollama", "0.40.26 (resting)"]],
    lines: [
      { time: now, from: "AIDirectio", text: "Problem shown: search-offline", problem: true },
      { time: now - 60, from: "Gateway", text: "Started the gateway", problem: false },
      { time: now - 61, from: "AIDirectio", text: "AIDirectio 0.4.0 started", problem: false },
    ],
    services: true,
  };
  let { close }: { close: () => void } = $props();
  let log = $state.raw<Log>();
  let problems = $state(false);
  let said = $state("");
  let problem = $state<[string, string] | undefined>();
  const lines = $derived(log?.lines.filter((line) => line.problem || !problems) ?? []);
  const when = dates({ dateStyle: "short", timeStyle: "medium" });
  onMount(async () => {
    try { log = real ? await invoke<Log>("read_log") : sample; } catch (error) { problem = explainProblem(error); }
  });
  async function give(how: "copy_log" | "save_log") {
    said = "";
    problem = undefined;
    try {
      const done = real ? await invoke(how, { problems }) : true;
      if (done !== false) said = how === "copy_log" ? t("Copied.") : t("Saved.");
    } catch (error) {
      problem = explainProblem(error);
    }
  }
</script>

<Popup title={t("Log")} wide {close}>
  {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
  {#if !log}
    {#if !problem}<p>{t("Reading the log…")}</p>{/if}
  {:else}
    <dl>{#each log.about as [name, value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}</dl>
    {#if !log.services}<Notice tone="look" title={t("Only a Part of the Log")} text={t("Your account may not read what AIDirectio's services wrote. An account with admin rights can.")} />{/if}
    <div class="row tools">
      <label class="row"><input type="checkbox" bind:checked={problems} /> {t("Only problems")}</label>
      <span class="row">
        <strong aria-live="polite">{said}</strong>
        <button class="button" onclick={() => give("copy_log")}>{t("Copy")}</button>
        <button class="button" onclick={() => give("save_log")}>{t("Save as File")}</button>
      </span>
    </div>
    {#if lines.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (so that the arrow keys can scroll it) -->
      <ol tabindex="0" aria-label={t("Log, newest first")}>
        {#each lines as line, place (place)}
          <li class={{ problem: line.problem }}><span class="small soft">{when.format(line.time * 1000)} · {line.from}{line.problem ? ` · ${t("Problem")}` : ""}</span><span class="text">{line.text}</span></li>
        {/each}
      </ol>
    {:else}<p>{problems ? t("No problems in the last 7 days.") : t("Nothing here yet.")}</p>{/if}
    <p class="small soft">{t("Read it before you give it to somebody. It isn't sent anywhere by itself.")}</p>
  {/if}
</Popup>

<style>
  dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr)); gap: 0.375rem 2rem; margin: 0; }
  dl div { display: flex; justify-content: space-between; gap: 1rem; border-bottom: 1px solid var(--line); padding-bottom: 0.25rem; }
  dt { color: var(--soft); flex: none; }
  dd { margin: 0; text-align: right; overflow-wrap: anywhere; }
  .tools { justify-content: space-between; }
  ol { list-style: none; margin: 0; padding: 0; max-height: 40vh; overflow-y: auto; border: 1px solid var(--line); border-radius: 0.875rem; background: var(--raised); }
  li { display: grid; padding: 0.5rem 0.875rem; border-bottom: 1px solid var(--line); }
  li:last-child { border-bottom: 0; }
  .problem { box-shadow: inset 3px 0 0 var(--look); }
  .text { font-family: ui-monospace, monospace; font-size: 0.875rem; overflow-wrap: anywhere; user-select: text; }
</style>
