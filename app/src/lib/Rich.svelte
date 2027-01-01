<script lang="ts">
  import { fill, translated, type Values } from "./language.svelte";

  // A text with **bold** and `code` parts, which may stand elsewhere in another language. The values are filled in
  // last and shown as they are, so nothing in them can become a sign of ours.
  let { text, values }: { text: string; values?: Values } = $props();
  const parts = $derived(translated(text).split(/(\*\*.+?\*\*|`.+?`)/).filter(Boolean));
</script>

{#each parts as one}{#if one.startsWith("**")}<strong>{fill(one.slice(2, -2), values)}</strong>{:else if one.startsWith("`")}<code>{fill(one.slice(1, -1), values)}</code>{:else}{fill(one, values)}{/if}{/each}
