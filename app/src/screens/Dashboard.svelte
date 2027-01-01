<script lang="ts">
  import { num, say, t } from "../lib/language.svelte";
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
  const bytes = (value: number) => (value >= 1e12 ? t("{size} TB", { size: num(value / 1e12, 1) }) : value >= 1e10 ? t("{size} GB", { size: num(Math.round(value / 1e9)) }) : t("{size} GB", { size: num(value / 1e9, 1) }));
  const heat = (celsius: number) => (celsius >= 88 ? t("Very hot") : celsius >= 80 ? t("Warm, which is fine") : t("Normal"));

  const show = (value = 0) => num(value, Number.isInteger(value) ? 0 : 1);

  type Reading = { name: string; unit: string; max: number; note: string; values: number[] };
  const cards = $derived.by(() => {
    if (!now) return [];
    const { card, memory_mib } = now.readings;
    const all: (Omit<Reading, "values"> & { of(one: Now): number | null })[] = [
      { name: t("Graphics Card"), unit: "%", max: 100, note: t("in use"), of: (one) => whole(one.readings.card?.percent) },
      { name: t("Graphics Memory"), unit: t("GB"), max: gb(card?.memory_mib) ?? 1, note: t("of {total} GB, all programs together", { total: show(gb(card?.memory_mib) ?? 0) }), of: (one) => gb(one.readings.card?.used_mib) },
      { name: t("Card Temperature"), unit: "°C", max: 100, note: heat(card?.celsius ?? 0), of: (one) => whole(one.readings.card?.celsius) },
      { name: t("Card Power"), unit: "W", max: 0, note: "", of: (one) => whole(one.readings.card?.watts) },
      { name: t("Processor"), unit: "%", max: 100, note: t("in use"), of: (one) => one.readings.processor_percent },
      { name: t("Memory"), unit: t("GB"), max: gb(memory_mib) ?? 1, note: t("of {total} GB", { total: show(gb(memory_mib) ?? 0) }), of: (one) => gb(one.readings.memory_used_mib) },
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
    <h1>{t("Dashboard")}</h1>
    <button class="button" aria-pressed={numbers} onclick={() => (numbers = !numbers)}>{numbers ? t("Show as Charts") : t("Show as Numbers")}</button>
  </div>
  {#if updates.working || now?.engine === "outdated"}<Update {updates} ended={look} />
  {:else if failed}<Notice tone="look" title={t("No New Numbers")} text={t("AIDirectio couldn't look at your computer. It keeps trying.")} />
  {:else if summary}<Notice tone={summary.tone} title={summary.title} text={summary.text}>{#if summary.link}<a class="button" href={summary.link[1]}>{summary.link[0]}</a>{/if}</Notice>
  {:else}<p class="soft">{t("Looking at your computer.")}</p>{/if}

  {#if now && numbers}
    <div class="card scroll">
      <table class="number">
        <thead><tr><th>{t("Last Minute")}</th><th>{t("Now")}</th><th>{t("Lowest")}</th><th>{t("Highest")}</th></tr></thead>
        <tbody>{#each cards as one}<tr><th>{one.name} ({one.unit})</th><td>{show(one.values.at(-1))}</td><td>{show(Math.min(...one.values))}</td><td>{show(Math.max(...one.values))}</td></tr>{/each}</tbody>
      </table>
    </div>
  {:else if now}
    <div class="grid">
      {#each cards as one (one.name)}
        <section class="card">
          <h2 class="name">{one.name}</h2>
          <p><strong class="big">{show(one.values.at(-1))}</strong> {one.unit} <span class="soft small">{one.note}</span></p>
          <Spark values={one.values} unit={one.unit} max={one.max} label={one.name} every={EVERY} />
        </section>
      {/each}
    </div>
  {/if}

  {#if now}
    <div class="grid">
      {#if now.readings.card?.asleep}
        <section class="card"><h2 class="name">{t("Graphics Card")}</h2><p><strong class="big">{t("Asleep")}</strong></p><p class="small soft">{t("It saves power and wakes up when a model needs it.")}</p></section>
      {/if}
      <section class="card">
        <h2 class="name">{t("Answer Speed")}</h2>
        {#if now.speed}
          <p><strong class="big">{num(Math.round(now.speed.tokens_per_second))}</strong> {t("tokens per second")}</p>
          <p class="small soft">{t("{title}, last answer. A token is a short word or a part of one.", { title: now.speed.title })}</p>
        {:else}<p class="soft">{t("Ask something in the chat to see it.")}</p>{/if}
      </section>
      {#if now.drive}
        <section class="card">
          <h2 class="name">{t("Drive for Models")}</h2>
          <p><strong class="big">{bytes(now.drive.free)}</strong> <span class="soft small">{t("free of {total}", { total: bytes(now.drive.total) })}</span></p>
          <progress max={now.drive.total} value={now.drive.total - now.drive.free} aria-label={t("Used: {used} of {total}", { used: bytes(now.drive.total - now.drive.free), total: bytes(now.drive.total) })}></progress>
        </section>
      {/if}
    </div>

    <section class="card stack">
      <h2>{t("In Memory")}</h2>
      {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
      {#if now.loaded.length}
        <ul class="list">
          {#each now.loaded as one}
            <li><strong>{one.title}</strong> <span class="soft small">{bytes(one.size)}</span><br />{say(place(one), one.context > 0 && t("It keeps about {count} tokens of a chat in mind.", { count: num(one.context) }))}</li>
          {/each}
        </ul>
        <div class="row"><button class="button" disabled={now.answering || freeing} onclick={free}>{t("Free This Memory")}</button><span class="small soft">{t("It also happens by itself after 5 quiet minutes. The next answer then takes a little longer to start.")}</span></div>
      {:else}
        <p class="soft">{t("No model is loaded, so none uses memory.")}</p>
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
