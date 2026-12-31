<script lang="ts">
  import { session } from "../lib/chat.svelte";
  import Notice from "../lib/Notice.svelte";
  import { look as kept, useLook, type Look } from "../lib/look";
  import { onMount } from "svelte";
  import { real } from "../lib/computer";
  import { explainProblem } from "../lib/ollama";
  import { invoke } from "@tauri-apps/api/core";
  import { updates } from "../lib/updates.svelte";
  const styles = [["", "Same as system"], ["light", "Light"], ["dark", "Dark"]] as const;
  let look = $state<Look>(kept());
  let word = $state("");
  let asking = $state(false);
  let deleted = $state(false);
  let chats = $state<"" | "asking" | "deleting" | "deleted">("");
  let problem = $state<[string, string] | undefined>();
  let looks = $state(true);
  onMount(async () => { if (real) looks = await invoke<boolean>("looks_for_updates").catch(() => true); });
  async function change() {
    if (!real) return;
    await invoke("look_for_updates", { yes: looks }).catch(() => { looks = !looks; });
    await updates.ask();
  }
  async function deleteChats() {
    chats = "deleting";
    problem = undefined;
    try {
      await session.removeAll();
      chats = "deleted";
    } catch (error) {
      problem = explainProblem(error);
      chats = "";
    }
  }
  $effect(() => useLook(look));
</script>

<div class="stack wide arrive">
  <h1>Settings</h1>
  <section class="card stack">
    <h2>Appearance</h2>
    <div class="looks">
      {#each styles as [value, name]}
        <label class="look-card"><span class={["sample", value]} aria-hidden="true"><i></i><b></b></span><span class="row"><input type="radio" name="look" {value} bind:group={look} /> {name}</span></label>
      {/each}
    </div>
  </section>
  <section class="card stack">
    <h2>Running</h2>
    <label class="row"><input type="checkbox" checked /> Start AIDirectio when I log in</label>
    <label class="row"><input type="checkbox" bind:checked={looks} onchange={change} /> Tell me about new versions of AIDirectio</label>
    <p class="small soft">Once a day, AIDirectio asks GitHub for its newest version. GitHub sees this computer's internet address, as every website does, and nothing about you or your chats. New versions of the engines come with it.</p>
  </section>
  <section class="card stack">
    <h2>Chats</h2>
    <p>Your chats are encrypted on this computer. The key is in your system's password store.</p>
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if chats === "deleted"}
      <p>All chats and their key are deleted.</p>
    {:else if chats}
      <p>This deletes every chat and the key. Copies in your backups can't be opened afterwards, unless the password store is in the backup too. It can't be undone.</p>
      <div class="row"><button class="button" disabled={chats === "deleting"} onclick={() => (chats = "")}>Keep My Chats</button><button class="button risky" disabled={chats === "deleting"} onclick={deleteChats}>Delete All Chats</button></div>
    {:else}
      <div><button class="button risky" onclick={() => (chats = "asking")}>Delete All Chats…</button></div>
    {/if}
  </section>
  <section class="card stack">
    <h2>Delete Everything</h2>
    {#if deleted}
      <p>In the real app, your chats, models, device access and settings would now be gone.</p>
    {:else if asking}
      <p>This deletes all chats, models, device access and settings from this computer. It can't be undone.</p>
      <label class="stack tight">Type DELETE to confirm <input class="field" bind:value={word} autocomplete="off" /></label>
      <div class="row"><button class="button" onclick={() => { asking = false; word = ""; }}>Cancel</button><button class="button risky" disabled={word !== "DELETE"} onclick={() => (deleted = true)}>Delete Everything</button></div>
    {:else}
      <p>Remove all chats, models, device access and settings from this computer.</p>
      <div><button class="button risky" onclick={() => (asking = true)}>Delete Everything…</button></div>
    {/if}
  </section>
</div>

<style>
  .wide { max-width: 48rem; }
  .card > label.row { min-height: 2.75rem; flex-wrap: nowrap; }
  .looks { display: grid; grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr)); gap: 1rem; }
  .look-card { display: grid; gap: 0.75rem; padding: 0.625rem 0.625rem 0.875rem; border: 1px solid var(--line); border-radius: 1.125rem; background: var(--raised); cursor: pointer; }
  .look-card:hover { border-color: var(--edge); }
  .look-card:has(:checked) { border-color: var(--brass); box-shadow: inset 0 0 0 1px var(--brass); }
  .look-card .row { padding-left: 0.375rem; }
  /* A tiny window in each look. */
  .sample { --a: #eff3ef; --b: #fff; position: relative; display: block; height: 6rem; border-radius: 0.75rem; overflow: hidden; background: var(--a); box-shadow: inset 0 0 0 1px var(--line); }
  .sample.dark { --a: #0a110e; --b: #192620; }
  .sample:not(.light, .dark) { background: linear-gradient(115deg, #eff3ef 62%, #0a110e 62%); }
  .sample::before { content: ""; position: absolute; inset: 0 76% 0 0; background: var(--lacquer); }
  .sample i, .sample b { position: absolute; left: 34%; height: 1.125rem; border-radius: 0.375rem; background: var(--b); box-shadow: 0 0 0 1px #7b8c8340; }
  .sample i { top: 1.25rem; right: 12%; } .sample b { top: 3.375rem; right: 42%; background: linear-gradient(#cfae6b, #a98645); box-shadow: none; }
</style>
