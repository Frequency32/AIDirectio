<script lang="ts">
  import { say, t } from "./language.svelte";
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
      <p><strong>{t("Downloading the new version.")}</strong> {t("Next, your system asks for your password.")}</p>
      <progress value={progress.bytes} max={progress.total} aria-label={t("Download progress")}></progress>
      <button class="button" onclick={() => cancelInstall()}>{t("Stop")}</button>
    {:else if working}
      <p><strong>{t("Installing.")}</strong> {t("Type your password in the window that opens. After a minute or two, AIDirectio starts anew by itself.")}</p>
      <progress aria-label={t("Installing")}></progress>
    {:else if updates.news.state === "new"}
      <p>
        {#if updates.newsProblem}<strong>{updates.newsProblem[0]}.</strong> {updates.newsProblem[1]}
        {:else}<strong>{t("AIDirectio {version} Is Ready.", { version: updates.news.version })}</strong> {say(t("It's signed by its maker."), session.live ? t("Wait until the answer is written.") : t("Your chats and models stay as they are."))}{/if}
      </p>
      <button class="button main" disabled={!!updates.working || !!session.live} onclick={() => updates.renew()}>{t("Update")}</button>
    {/if}
  </section>
{/if}

<style>
  section { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem 1.25rem; padding: 0.75rem 2rem; border-bottom: 1px solid var(--line); background: var(--raised); }
  p { flex: 1 1 20rem; max-width: none; }
  progress { flex: 0 1 12rem; }
</style>
