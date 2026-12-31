<script lang="ts">
  import { onMount } from "svelte";
  import { session } from "./chat.svelte";
  import { cancelInstall } from "./ollama";
  import { updates as shared, type Updates } from "./updates.svelte";

  // The line about a new version of AIDirectio itself, above every screen. Its button updates right here.
  let { updates = shared }: { updates?: Updates } = $props();
  const working = $derived(updates.working?.what === "app" ? updates.working : null);
  const progress = $derived(working?.progress);
  onMount(() => {
    void updates.ask();
    // It really asks only once a day.
    const timer = setInterval(() => void updates.ask(), 60 * 60 * 1000);
    return () => clearInterval(timer);
  });
</script>

{#if working || updates.news.state === "new"}
  <section aria-live="polite">
    {#if progress?.stage === "downloading"}
      <p><strong>Downloading the new version.</strong> Next, your system asks for your password.</p>
      <progress value={progress.bytes} max={progress.total} aria-label="Download progress"></progress>
      <button class="button" onclick={() => cancelInstall()}>Stop</button>
    {:else if working}
      <p><strong>Installing.</strong> Type your password in the window that opens. After a minute or two, AIDirectio starts anew by itself.</p>
      <progress aria-label="Installing"></progress>
    {:else if updates.news.state === "new"}
      <p>
        {#if updates.newsProblem}<strong>{updates.newsProblem[0]}.</strong> {updates.newsProblem[1]}
        {:else}<strong>AIDirectio {updates.news.version} Is Ready.</strong> It's signed by its maker. {session.live ? "Wait until the answer is written." : "Your chats and models stay as they are."}{/if}
      </p>
      <button class="button main" disabled={!!updates.working || !!session.live} onclick={() => updates.renew()}>Update</button>
    {/if}
  </section>
{/if}

<style>
  section { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem 1.25rem; padding: 0.75rem 2rem; border-bottom: 1px solid var(--line); background: var(--raised); }
  p { flex: 1 1 20rem; max-width: none; }
  progress { flex: 0 1 12rem; }
</style>
