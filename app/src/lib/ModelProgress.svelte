<script lang="ts">
  import { say, t, w } from "./language.svelte";
  import { gb } from "./models";
  import { cancelInstall, type Progress } from "./ollama";

  let { now }: { now: Progress | { stage: "removing" } } = $props();
  const words = { downloading: w("Downloading"), checking: w("Checking the file"), copying: w("Putting it in place"), installing: w("Waiting for your password"), removing: w("Deleting") };
</script>

<div class="stack tight">
  {#if "bytes" in now}
    <progress value={now.bytes} max={now.total} aria-label={t(words[now.stage])}></progress>
    <div class="row apart small soft">
      <span class="number">{say(t("{stage}: {bytes} of {total}.", { stage: t(words[now.stage]), bytes: gb(now.bytes), total: gb(now.total) }), now.stage === "downloading" && t("If you stop, it goes on from there next time."))}</span>
      {#if now.stage !== "copying"}<button class="button" onclick={() => cancelInstall()}>{t("Stop")}</button>{/if}
    </div>
  {:else}
    <progress aria-label={t(words[now.stage])}></progress>
    <span class="small soft">{t(words[now.stage])}…</span>
  {/if}
</div>
