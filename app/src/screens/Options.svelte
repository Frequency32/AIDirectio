<script lang="ts">
  import Select from "../lib/Select.svelte";
  import { num, say, t } from "../lib/language.svelte";
  import { onMount } from "svelte";
  import { ENGINES, type EngineId } from "../lib/engines";
  import { nav } from "../lib/nav.svelte";
  import Notice from "../lib/Notice.svelte";
  import { explainProblem } from "../lib/ollama";
  import { backend as usual, groups, WORDS, type Backend, type Chosen, type Options } from "../lib/options";

  let { id = nav.now.step as EngineId, backend = usual(id) }: { id?: EngineId; backend?: Backend } = $props();
  let options = $state.raw<Options | undefined>();
  // Empty means automatic.
  let values = $state<Record<string, string | number | null | undefined>>({});
  let kept = $state("{}");
  let problem = $state<[string, string] | undefined>();
  let saved = $state(false);

  const engine = $derived(ENGINES[id]);
  const chosen = $derived(Object.fromEntries(Object.entries(values).filter(([, value]) => value !== "" && value != null).sort()) as Chosen);
  const changed = $derived(JSON.stringify(chosen) !== kept);

  function show(one: Chosen, settings: Options["settings"]) {
    values = Object.fromEntries(settings.map(({ id }) => [id, one[id] ?? ""]));
  }
  onMount(async () => {
    try {
      const found = await backend.read();
      show(found.chosen, found.settings);
      kept = JSON.stringify(chosen);
      options = found;
    } catch (error) {
      problem = explainProblem(error);
    }
  });
  async function save(event: SubmitEvent) {
    event.preventDefault();
    problem = undefined;
    const now = chosen;
    try {
      await backend.save(now);
      kept = JSON.stringify(now);
      saved = true;
    } catch (error) {
      problem = explainProblem(error);
    }
  }
</script>

{#if engine}
  <form class="stack page arrive" onsubmit={save}>
    <h1>{t("{name}: Advanced Options", { name: engine.name })}</h1>
    <p>{t("Everything works well on Automatic. An empty field is automatic too.")}</p>
    {#if options}
      {#each groups(options.settings) as group}
        <section class="card stack">
          <h2>{group.title}</h2>
          <p class="soft">{group.note}</p>
          {#each group.settings as { id: name, values: allowed } (name)}
            <div class="option">
              <label for={name}>{t(WORDS[name]?.name ?? name)}</label>
              {#if "range" in allowed}
                <input class="field number" id={name} type="number" min={allowed.range.min} max={allowed.range.max} step={allowed.range.step} placeholder={t("Automatic")} bind:value={values[name]} aria-describedby="{name}-help" />
              {:else}
                <Select id={name} value={String(values[name] ?? "")} choose={(next) => (values[name] = next)} label={t(WORDS[name]?.name ?? name)} help="{name}-help"
                  choices={[{ value: "", name: t("Automatic") }, ...allowed["one-of"].map((one) => ({ value: one, name: t(WORDS[name]?.choices?.[one] ?? one, { count: num(Number(one)) }) }))]} />
              {/if}
              <p class="soft small" id="{name}-help">{say(t(WORDS[name]?.help ?? ""), name === "threads" && t("This computer has {threads}.", { threads: options.threads }))}</p>
            </div>
          {/each}
        </section>
      {/each}
    {/if}
    <div class="bar stack" aria-live="polite">
      {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
      {#if options}
        <div class="row">
          <button class="button main" disabled={!changed}>{t("Save")}</button>
          <button class="button" type="button" disabled={!Object.keys(chosen).length} onclick={() => show({}, options!.settings)}>{t("Set All to Automatic")}</button>
          <span class="soft">{changed ? t("Not saved yet.") : saved ? t("Saved. It applies from your next question.") : ""}</span>
        </div>
      {/if}
    </div>
  </form>
{/if}

<style>
  .page { max-width: 46rem; margin: 0 auto; gap: 1.25rem; }
  .option { display: grid; grid-template-columns: 1fr 15rem; gap: 0.25rem 1rem; align-items: center; padding-top: 1rem; border-top: 1px solid var(--line); }
  .option p { grid-column: 1 / -1; }
  label { font-weight: 650; }
  .bar { position: sticky; bottom: -2.5rem; margin-bottom: -2.5rem; padding: 1rem 0; background: var(--page); border-top: 1px solid var(--line); }
  @media (max-width: 480px) { .option { grid-template-columns: 1fr; } }
</style>
