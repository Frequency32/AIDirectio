<script lang="ts" generics="Option extends { name: string }">
  import { t } from "./language.svelte";
  // Only in the design preview: switch between the results a real check could give.
  let { options, chosen = $bindable() }: { options: Option[]; chosen: Option } = $props();
</script>

<fieldset>
  <legend class="small soft">{t("Preview Another Result")}</legend>
  <div class="row">
    {#each options as option}
      <button type="button" class="small" aria-pressed={option === chosen} onclick={() => (chosen = option)}>{t(option.name)}</button>
    {/each}
  </div>
</fieldset>

<style>
  fieldset { margin: 0; padding: 0.625rem 1rem 1rem; border: 1px dashed var(--edge); border-radius: 1rem; min-width: 0; }
  .row { gap: 0.375rem; }
  button { padding: 0.25rem 0.875rem; min-height: 2rem; border: 1px solid var(--line); border-radius: 1rem; background: none; cursor: pointer; }
  button:hover { border-color: var(--brass); }
  button[aria-pressed="true"] { background: var(--ink); color: var(--page); border-color: var(--ink); }
</style>
