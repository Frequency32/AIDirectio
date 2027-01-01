<script lang="ts">
  import { list, num, say, t } from "./language.svelte";
  import { onMount, untrack, type Snippet } from "svelte";
  import Notice from "./Notice.svelte";
  import { cancelInstall } from "./ollama";
  import { nameOf, updates as shared, type Updates } from "./updates.svelte";

  // The one message about updates. Its button updates right here, on whatever screen it is.
  // `ended` is called after an update. `children` are shown if nothing needs one.
  let { updates = shared, ended, children }: { updates?: Updates; ended?: () => void; children?: Snippet } = $props();
  const gb = (bytes: number) => num(bytes / 1e9, 1);
  const size = $derived(updates.needs.reduce((all, one) => all + one.download, 0));
  const names = $derived(updates.needs.map((one) => nameOf(one.what)));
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
      <h2>{t("Updating {what}", { what: nameOf(updates.working.what) })}</h2>
      {#if progress?.stage === "downloading"}
        <p class="number">{say(t("{bytes} of {total} GB downloaded.", { bytes: gb(progress.bytes), total: gb(Math.max(progress.total, 1e8)) }), t("Next, your system asks for your password."))}</p>
        <progress value={progress.bytes} max={progress.total} aria-label={t("Download progress")}></progress>
        <div><button class="button" onclick={() => cancelInstall()}>{t("Stop")}</button></div>
      {:else}
        <p>{t("Type your password in the window that opens. The update then takes up to a minute.")}</p>
        <progress aria-label={t("Updating")}></progress>
      {/if}
    </section>
  {:else}
    {#if updates.problem}<Notice tone="look" title={updates.problem[0]} text={updates.problem[1]} />{/if}
    {#if updates.needs.length}
      <Notice tone="look" title={t("An Update Is Ready")} text={say(t("For {names}.", { names: list(names) }), size ? t("It downloads {size} GB, then your system asks for your password.", { size: gb(size) }) : t("Your system asks for your password."), t("Chatting pauses meanwhile."), t("Your chats and models stay as they are."))}>
        <button class="button main" disabled={!!updates.working} onclick={() => updates.start()}>{t("Update")}</button>
      </Notice>
    {:else if updates.looked}{@render children?.()}{/if}
  {/if}
</div>

<style>
  .stack:not(:has(> :global(*))) { display: none; }
</style>
