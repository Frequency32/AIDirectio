<script lang="ts">
  import { t } from "./language.svelte";
  import Lock from "@lucide/svelte/icons/lock";

  // Who can reach the AI, drawn as the path a message takes. It is on every screen, so the answer is never hidden.
  // `now`: only what is built already. `open`: allowed devices can reach it. Without it, the design with remote access.
  let { now = false, open = false, large = false }: { now?: boolean; open?: boolean; large?: boolean } = $props();
  const stops = $derived(now ? [
    { name: open ? t("This Window and Your Devices") : t("This Window"), detail: "" },
    { name: "AIDirectio", detail: "" },
    { name: t("Your Engine"), detail: "" },
  ] : [
    { name: t("Your Devices"), detail: t("{count} approved", { count: 2 }) },
    { name: "Tailscale", detail: t("Private network") },
    { name: "AIDirectio", detail: t("Checks each key") },
    { name: "Ollama", detail: t("This computer only") },
  ]);
</script>

<div class={["reach", { large }]}>
  <ol aria-label={t("The path from your devices to the AI")}>
    {#each stops as stop, i}
      <li>
        {#if i}<span class="link"><Lock size={large ? 16 : 12} aria-label={t("Encrypted or local connection")} /></span>{/if}
        <span class="stop"><strong>{stop.name}</strong>{#if large}<span class="soft small">{stop.detail}</span>{/if}</span>
      </li>
    {/each}
  </ol>
  {#if !large}<span class="verdict">{now && !open ? t("Only on this computer") : t("Only your devices can get in")}</span>{/if}
</div>

<style>
  .reach { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.25rem 1.25rem; font-size: 0.875rem; }
  ol { display: flex; flex-wrap: wrap; align-items: center; row-gap: 0.25rem; list-style: none; padding: 0; }
  li { display: flex; align-items: center; }
  .stop { display: grid; }
  .stop strong { font-weight: 550; }
  .link { display: flex; align-items: center; gap: 0.25rem; margin: 0 0.625rem; color: var(--brass); }
  .link::before, .link::after { content: ""; width: 1.25rem; height: 1px; background: linear-gradient(90deg, transparent, currentColor); }
  .link::after { scale: -1 1; }
  .verdict { display: flex; align-items: center; gap: 0.5rem; padding: 0.1875rem 0.875rem; border-radius: 1rem; background: var(--private-wash); color: var(--private); font-weight: 600; }
  .verdict::before { content: ""; width: 0.5rem; height: 0.5rem; border-radius: 50%; background: currentColor; }
  @media (max-width: 900px) { .link { margin: 0 0.375rem; } .link::before, .link::after { width: 0.5rem; } }
  .large { font-size: 1rem; }
  .large .link::before, .large .link::after { width: clamp(0.375rem, 1.25vw, 1.5rem); }
  .large .stop { padding: 0.75rem 1.125rem; border: 1px solid var(--line); border-radius: 1rem; background: var(--raised); }
</style>
