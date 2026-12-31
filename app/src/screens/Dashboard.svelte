<script lang="ts">
  import { onMount } from "svelte";
  import { backend as usual, EVERY, KEEP, place, sum, type Backend, type Now } from "../lib/dashboard";
  import Notice from "../lib/Notice.svelte";
  import { explainProblem } from "../lib/ollama";
  import Spark from "../lib/Spark.svelte";
  import Update from "../lib/Update.svelte";
  import { updates as shared, type Updates } from "../lib/updates.svelte";

  let { backend = usual, updates = shared }: { backend?: Backend; updates?: Updates } = $props();
  let past = $state.raw<Now[]>([]);
  let numbers = $state(false);
  let failed = $state(false);
  let freeing = $state(false);
  let problem = $state<[string, string] | undefined>();
  const now = $derived(past.at(-1));
  const summary = $derived(now && sum(now));

  async function look() {
    try {
      const next = await backend.look();
      past = [...past, next].slice(-KEEP);
      failed = false;
    } catch {
      failed = true;
    }
  }
  // One look at a time, and none while the window is hidden.
  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let open = true;
    const next = async () => {
      if (!document.hidden) await look();
      if (open) timer = setTimeout(next, EVERY * 1000);
    };
    void next();
    return () => { open = false; clearTimeout(timer); };
  });
  async function free() {
    freeing = true;
    problem = undefined;
    try {
      await backend.unload();
    } catch (error) {
      problem = explainProblem(error);
    }
    await look();
    freeing = false;
  }

  const gb = (mib: number | null | undefined) => (mib == null ? null : Math.round((mib / 1024) * 10) / 10);
  const whole = (value: number | null | undefined) => (value == null ? null : Math.round(value));
  const bytes = (value: number) => (value >= 1e12 ? `${(value / 1e12).toFixed(1)} TB` : value >= 1e10 ? `${Math.round(value / 1e9)} GB` : `${(value / 1e9).toFixed(1)} GB`);
  const heat = (celsius: number) => (celsius >= 88 ? "Very hot" : celsius >= 80 ? "Warm, which is fine" : "Normal");

  type Reading = { name: string; unit: string; max: number; note: string; values: number[] };
  const cards = $derived.by(() => {
    if (!now) return [];
    const { card, memory_mib } = now.readings;
    const all: (Omit<Reading, "values"> & { of(one: Now): number | null })[] = [
      { name: "Graphics Card", unit: "%", max: 100, note: "in use", of: (one) => whole(one.readings.card?.percent) },
      { name: "Graphics Memory", unit: "GB", max: gb(card?.memory_mib) ?? 1, note: `of ${gb(card?.memory_mib)} GB, all programs together`, of: (one) => gb(one.readings.card?.used_mib) },
      { name: "Card Temperature", unit: "°C", max: 100, note: heat(card?.celsius ?? 0), of: (one) => whole(one.readings.card?.celsius) },
      { name: "Card Power", unit: "W", max: 0, note: "", of: (one) => whole(one.readings.card?.watts) },
      { name: "Processor", unit: "%", max: 100, note: "in use", of: (one) => one.readings.processor_percent },
      { name: "Memory", unit: "GB", max: gb(memory_mib) ?? 1, note: `of ${gb(memory_mib)} GB`, of: (one) => gb(one.readings.memory_used_mib) },
    ];
    // Something the computer doesn't tell isn't shown.
    return all.filter(({ of }) => of(now) !== null).map(({ of, ...one }): Reading => {
      const values: number[] = [];
      for (const value of past.map(of)) value === null ? (values.length = 0) : values.push(value);
      return { ...one, values, max: one.max || Math.max(50, ...values) };
    });
  });
</script>

<div class="stack wide arrive">
  <div class="row apart">
    <h1>Dashboard</h1>
    <button class="button" aria-pressed={numbers} onclick={() => (numbers = !numbers)}>{numbers ? "Show as Charts" : "Show as Numbers"}</button>
  </div>
  {#if updates.working || now?.engine === "outdated"}<Update {updates} ended={look} />
  {:else if failed}<Notice tone="look" title="No New Numbers" text="AIDirectio couldn't look at your computer. It keeps trying." />
  {:else if summary}<Notice tone={summary.tone} title={summary.title} text={summary.text}>{#if summary.link}<a class="button" href={summary.link[1]}>{summary.link[0]}</a>{/if}</Notice>
  {:else}<p class="soft">Looking at your computer.</p>{/if}

  {#if now && numbers}
    <div class="card scroll">
      <table class="number">
        <thead><tr><th>Last Minute</th><th>Now</th><th>Lowest</th><th>Highest</th></tr></thead>
        <tbody>{#each cards as one}<tr><th>{one.name} ({one.unit})</th><td>{one.values.at(-1)}</td><td>{Math.min(...one.values)}</td><td>{Math.max(...one.values)}</td></tr>{/each}</tbody>
      </table>
    </div>
  {:else if now}
    <div class="grid">
      {#each cards as one (one.name)}
        <section class="card">
          <h2 class="name">{one.name}</h2>
          <p><strong class="big">{one.values.at(-1)}</strong> {one.unit} <span class="soft small">{one.note}</span></p>
          <Spark values={one.values} unit={one.unit} max={one.max} label={one.name} every={EVERY} />
        </section>
      {/each}
    </div>
  {/if}

  {#if now}
    <div class="grid">
      {#if now.readings.card?.asleep}
        <section class="card"><h2 class="name">Graphics Card</h2><p><strong class="big">Asleep</strong></p><p class="small soft">It saves power and wakes up when a model needs it.</p></section>
      {/if}
      <section class="card">
        <h2 class="name">Answer Speed</h2>
        {#if now.speed}
          <p><strong class="big">{Math.round(now.speed.tokens_per_second)}</strong> tokens per second</p>
          <p class="small soft">{now.speed.title}, last answer. A token is a short word or a part of one.</p>
        {:else}<p class="soft">Ask something in the chat to see it.</p>{/if}
      </section>
      {#if now.drive}
        <section class="card">
          <h2 class="name">Drive for Models</h2>
          <p><strong class="big">{bytes(now.drive.free)}</strong> free <span class="soft small">of {bytes(now.drive.total)}</span></p>
          <progress max={now.drive.total} value={now.drive.total - now.drive.free} aria-label="Used: {bytes(now.drive.total - now.drive.free)} of {bytes(now.drive.total)}"></progress>
        </section>
      {/if}
    </div>

    <section class="card stack">
      <h2>In Memory</h2>
      {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
      {#if now.loaded.length}
        <ul class="list">
          {#each now.loaded as one}
            <li><strong>{one.title}</strong> <span class="soft small">{bytes(one.size)}</span><br />{place(one)}.{one.context ? ` It keeps about ${one.context.toLocaleString("en")} tokens of a chat in mind.` : ""}</li>
          {/each}
        </ul>
        <div class="row"><button class="button" disabled={now.answering || freeing} onclick={free}>Free This Memory</button><span class="small soft">It also happens by itself after 5 quiet minutes. The next answer then takes a little longer to start.</span></div>
      {:else}
        <p class="soft">No model is loaded, so none uses memory.</p>
      {/if}
    </section>
  {/if}
</div>

<style>
  .wide { max-width: 72rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(16rem, 1fr)); gap: 1.25rem; }
  .grid .card { display: grid; gap: 0.5rem; align-content: start; min-width: 0; }
  .name { color: var(--soft); font: 600 0.875rem/1.4 "Hanken Grotesk Variable", system-ui, sans-serif; }
  .big { font-size: 2.5rem; font-weight: 500; line-height: 1.1; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
  .row .small { flex: 1; }
  progress { height: 0.75rem; }
  .scroll { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: 0.75rem 0.5rem; text-align: right; border-top: 1px solid var(--line); }
  thead th { border-top: 0; color: var(--soft); font-size: 0.875rem; }
  th:first-child { text-align: left; font-weight: 600; }
</style>
