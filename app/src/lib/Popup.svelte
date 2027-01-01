<script lang="ts">
  import { t } from "./language.svelte";
  import { onMount, type Snippet } from "svelte";

  // A small window over the page. Esc, a click beside it and its Close button all end it.
  let { title, close, wide = false, children }: { title: string; close: () => void; wide?: boolean; children: Snippet } = $props();
  let box: HTMLDialogElement;
  let end: HTMLButtonElement;
  const id = $props.id();
  onMount(() => { box.showModal(); end.focus(); });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (Esc does the same) -->
<dialog class={{ wide }} bind:this={box} aria-labelledby={id} onclose={close} onclick={(event) => { if (event.target === box) box.close(); }}>
  <div class="inside">
    <h2 {id}>{title}</h2>
    {@render children()}
    <button class="button" bind:this={end} onclick={() => box.close()}>{t("Close")}</button>
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(25rem, calc(100vw - 2rem)); max-height: calc(100vh - 2rem); padding: 0; border: 1px solid var(--line); border-radius: var(--round); background: var(--card); color: var(--ink); box-shadow: var(--shadow); }
  dialog.wide { width: min(56rem, calc(100vw - 2rem)); }
  .wide .inside { justify-items: stretch; text-align: left; }
  .wide .button { justify-self: center; }
  dialog::backdrop { background: #04100bb3; }
  .inside { display: grid; gap: 1.25rem; justify-items: center; padding: 1.75rem; text-align: center; }
  @media (prefers-reduced-motion: no-preference) {
    dialog { animation: arrive 250ms var(--out); }
    @keyframes arrive { from { opacity: 0; translate: 0 0.75rem; } }
  }
</style>
