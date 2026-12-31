<script lang="ts">
  import { real } from "../lib/computer";
  import ModelList from "../lib/ModelList.svelte";
  import Engines from "../lib/Engines.svelte";
  import { models as sampleModels } from "../lib/sample";
  let models = $state(sampleModels.map((one) => ({ ...one })));
  let removing = $state("");
</script>

<div class="stack wide arrive">
  <h1>Engines and Models</h1>
  <section class="card stack">
    <h2>Engines</h2>
    <p class="soft">The programs that run your models. One is enough.</p>
    <Engines advanced />
  </section>
  <section class="card stack">
    <h2>Models</h2>
    {#if real}<ModelList />{:else}
    <ul class="list">
      {#each models as one}
        <li class="row apart">
          <div><strong>{one.name}</strong> <span class="soft small">{one.size}</span><br />{one.good}<br /><span class="small {one.fit}">{one.fitText}</span></div>
          {#if removing === one.id}
            <div class="row"><span>Delete it and free {one.size}?</span>
              <button class="button" onclick={() => (removing = "")}>Keep</button>
              <button class="button risky" onclick={() => { one.installed = false; removing = ""; }}>Delete Model</button></div>
          {:else if one.installed}
            <button class="button" onclick={() => (removing = one.id)}>Delete…</button>
          {:else}
            <button class="button" onclick={() => (one.installed = true)}>Download</button>
          {/if}
        </li>
      {/each}
    </ul>
    {/if}
  </section>
</div>
