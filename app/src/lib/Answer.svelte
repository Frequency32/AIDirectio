<script lang="ts">
  import { format, type Span } from "./format";
  let { text }: { text: string } = $props();
  const blocks = $derived(format(text));
</script>

{#snippet line(spans: Span[])}{#each spans as one}{#if one.kind === "bold"}<strong>{one.text}</strong>{:else if one.kind === "code"}<code>{one.text}</code>{:else}{one.text}{/if}{/each}{/snippet}

<div class="answer">
  {#each blocks as block}
    {#if block.kind === "code"}<pre><code>{block.text}</code></pre>
    {:else}<p class={{ heading: block.kind === "heading" }}>{@render line(block.spans)}</p>{/if}
  {/each}
</div>

<style>
  .answer { display: grid; gap: 0.875rem; min-width: 0; font-size: 1.0625rem; line-height: 1.65; }
  p { white-space: pre-wrap; overflow-wrap: anywhere; }
  .heading { font-family: var(--title); font-size: 1.3125rem; line-height: 1.3; padding-top: 0.25rem; }
  code { font-size: 0.875em; padding: 0.0625rem 0.375rem; border-radius: 0.375rem; background: var(--sunken); }
  pre { margin: 0; padding: 1rem 1.25rem; border: 1px solid var(--line); border-radius: 1rem; background: var(--sunken); overflow-x: auto; }
  pre code { padding: 0; background: none; overflow-wrap: normal; }
</style>
