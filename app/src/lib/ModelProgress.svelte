<script lang="ts">
  import { gb } from "./models";
  import { cancelInstall, type Progress } from "./ollama";

  let { now }: { now: Progress | { stage: "removing" } } = $props();
  const words = { downloading: "Downloading", checking: "Checking the file", copying: "Putting it in place", installing: "Waiting for your password", removing: "Deleting" };
</script>

<div class="stack tight">
  {#if "bytes" in now}
    <progress value={now.bytes} max={now.total} aria-label={words[now.stage]}></progress>
    <div class="row apart small soft">
      <span class="number">{words[now.stage]}: {gb(now.bytes)} of {gb(now.total)}.{#if now.stage === "downloading"} If you stop, it goes on from there next time.{/if}</span>
      {#if now.stage !== "copying"}<button class="button" onclick={() => cancelInstall()}>Stop</button>{/if}
    </div>
  {:else}
    <progress aria-label={words[now.stage]}></progress>
    <span class="small soft">{words[now.stage]}.</span>
  {/if}
</div>
