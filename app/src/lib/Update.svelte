<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import Notice from "./Notice.svelte";
  import { cancelInstall } from "./ollama";
  import { nameOf, updates as shared, type Updates } from "./updates.svelte";

  // The one message about updates. Its button updates right here, on whatever screen it is.
  // `ended` is called after an update. `children` are shown if nothing needs one.
  let { updates = shared, ended, children }: { updates?: Updates; ended?: () => void; children?: Snippet } = $props();
  const gb = (bytes: number) => (bytes / 1e9).toFixed(1);
  const size = $derived(updates.needs.reduce((all, one) => all + one.download, 0));
  const names = $derived(updates.needs.map((one) => nameOf(one.what)));
  const list = $derived(names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0]);
  const progress = $derived(updates.working?.progress);
  onMount(() => { void updates.look().catch(() => {}); });
  let seen = untrack(() => updates.ended);
  $effect(() => {
    if (updates.ended === seen) return;
    seen = updates.ended;
    untrack(() => ended?.());
  });
</script>

<div class="stack" aria-live="polite">
  {#if updates.working && updates.working.what !== "app"}
    <section class="card stack">
      <h2>Updating {nameOf(updates.working.what)}</h2>
      {#if progress?.stage === "downloading"}
        <p class="number">{gb(progress.bytes)} of {gb(Math.max(progress.total, 1e8))} GB downloaded. Next, your system asks for your password.</p>
        <progress value={progress.bytes} max={progress.total} aria-label="Download progress"></progress>
        <div><button class="button" onclick={() => cancelInstall()}>Stop</button></div>
      {:else}
        <p>Type your password in the window that opens. The update then takes up to a minute.</p>
        <progress aria-label="Updating"></progress>
      {/if}
    </section>
  {:else}
    {#if updates.problem}<Notice tone="look" title={updates.problem[0]} text={updates.problem[1]} />{/if}
    {#if updates.needs.length}
      <Notice tone="look" title="An Update Is Ready" text="For {list}. {size ? `It downloads ${gb(size)} GB, then your` : 'Your'} system asks for your password. Chatting pauses meanwhile. Your chats and models stay as they are.">
        <button class="button main" disabled={!!updates.working} onclick={() => updates.start()}>Update</button>
      </Notice>
    {:else if updates.looked}{@render children?.()}{/if}
  {/if}
</div>

<style>
  .stack:not(:has(> :global(*))) { display: none; }
</style>
