<script lang="ts">
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import OctagonAlert from "@lucide/svelte/icons/octagon-alert";
  import type { Snippet } from "svelte";
  import type { Tone } from "./sample";

  let { tone, title, text, children }: { tone: Tone; title: string; text: string; children?: Snippet } = $props();
  const icons = { private: CircleCheck, look: TriangleAlert, exposed: OctagonAlert };
  const Icon = $derived(icons[tone]);
</script>

<div class="notice {tone}">
  <span class="icon"><Icon size={20} strokeWidth={1.75} aria-hidden="true" /></span>
  <div class="stack tight">
    <h3>{title}</h3>
    <p>{text}</p>
    {#if children}<div class="row more">{@render children()}</div>{/if}
  </div>
</div>

<style>
  .notice { --tone: var(--private); --wash: var(--private-wash); display: grid; grid-template-columns: auto 1fr; gap: 1rem; padding: 1.125rem 1.25rem; border: 1px solid color-mix(in srgb, var(--tone) 28%, transparent); border-radius: var(--round); background: var(--wash); }
  .look { --tone: var(--look); --wash: var(--look-wash); }
  .exposed { --tone: var(--exposed); --wash: var(--exposed-wash); }
  .icon { display: grid; place-items: center; width: 2.25rem; height: 2.25rem; border-radius: 50%; background: color-mix(in srgb, var(--tone) 16%, transparent); color: var(--tone); }
  h3 { padding-top: 0.3125rem; font-size: 1.0625rem; }
  .more { margin-top: 0.625rem; }
  .more:not(:has(:global(*))) { display: none; }
</style>
