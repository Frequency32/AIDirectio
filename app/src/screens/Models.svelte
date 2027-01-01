<script lang="ts">
  import { t } from "../lib/language.svelte";
  import { real } from "../lib/computer";
  import ModelList from "../lib/ModelList.svelte";
  import { gb } from "../lib/models";
  import Engines from "../lib/Engines.svelte";
  import { models as sampleModels } from "../lib/sample";
  let models = $state(sampleModels.map((one) => ({ ...one })));
  let removing = $state("");
</script>

<div class="stack wide arrive">
  <h1>{t("Engines and Models")}</h1>
  <section class="card stack">
    <h2>{t("Engines")}</h2>
    <p class="soft">{t("The programs that run your models. One is enough.")}</p>
    <Engines advanced />
  </section>
  <section class="card stack">
    <h2>{t("Models")}</h2>
    {#if real}<ModelList />{:else}
    <ul class="list">
      {#each models as one}
        <li class="row apart">
          <div><strong>{one.name}</strong> <span class="soft small">{gb(one.size)}</span><br />{t(one.good)}<br /><span class="small {one.fit}">{t(one.fitText)}</span></div>
          {#if removing === one.id}
            <div class="row"><span>{t("Delete it and free {size}?", { size: gb(one.size) })}</span>
              <button class="button" onclick={() => (removing = "")}>{t("Keep")}</button>
              <button class="button risky" onclick={() => { one.installed = false; removing = ""; }}>{t("Delete Model")}</button></div>
          {:else if one.installed}
            <button class="button" onclick={() => (removing = one.id)}>{t("Delete…")}</button>
          {:else}
            <button class="button" onclick={() => (one.installed = true)}>{t("Download")}</button>
          {/if}
        </li>
      {/each}
    </ul>
    {/if}
  </section>
</div>
