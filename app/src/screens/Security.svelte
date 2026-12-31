<script lang="ts">
  import { onMount } from "svelte";
  import Notice from "../lib/Notice.svelte";
  import { backend as usual, headline, judge, type Backend, type Finding } from "../lib/security";
  import Update from "../lib/Update.svelte";
  import { updates as shared, type Updates } from "../lib/updates.svelte";

  let { backend = usual, updates = shared }: { backend?: Backend; updates?: Updates } = $props();
  let found = $state.raw<Finding[]>([]);
  let checked = $state<Date | undefined>();
  let checking = $state(false);

  async function check(now = false) {
    if (checking) return;
    checking = true;
    const [facts] = await Promise.all([backend.look(), updates.look().catch(() => {}), updates.ask(now)]);
    found = judge(facts, updates.news.state);
    checked = new Date();
    checking = false;
  }
  onMount(() => { void check(); });
</script>

<div class="stack wide arrive">
  <div class="row apart">
    <h1>{checked ? headline(found, updates.needs.length > 0 || updates.news.state === "new") : "Checking Your Computer"}</h1>
    <button class="button" disabled={checking || !!updates.working} onclick={() => check(true)}>{checking ? "Checking…" : "Check Again"}</button>
  </div>
  {#if checked}
    <Update {updates} ended={() => check()} />
    {#each found as one}
      <Notice tone={one.tone} title={one.title} text={one.text}>
        {#if one.link}<a class="button" href={one.link[1]}>{one.link[0]}</a>{/if}
      </Notice>
    {/each}
    <p class="small soft">Checked at {checked.toLocaleTimeString()}. This page finds common problems; it can't prove that a computer is safe.</p>
  {:else}
    <p class="soft">This takes a moment.</p>
  {/if}
</div>
