<script lang="ts">
  import { num, t } from "./language.svelte";
  // One reading over the last minute, with a crosshair. The dashboard's "Show as Numbers" is its table view.
  // `every`: seconds between two values.
  let { values, unit, max, label, every }: { values: number[]; unit: string; max: number; label: string; every: number } = $props();
  let at = $state<number | null>(null);
  let width = $state(240);
  const height = 64;
  // The newest is always at the right end, and the width is always one minute.
  const steps = $derived(60 / every);
  const x = (i: number) => ((steps - (values.length - 1 - i)) / steps) * (width - 8) + 4;
  const y = (value: number) => height - 4 - Math.min(1, value / max) * (height - 8);
  const line = $derived(values.map((value, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(value).toFixed(1)}`).join(""));

  const area = $derived(line && `${line}V${height - 4}H${x(0).toFixed(1)}Z`);

  function move(event: PointerEvent & { currentTarget: HTMLElement }) {
    const box = event.currentTarget.getBoundingClientRect();
    const share = (event.clientX - box.left - 4) / (box.width - 8);
    at = Math.max(0, Math.min(values.length - 1, Math.round(values.length - 1 - (1 - share) * steps)));
  }
</script>

<div class="spark" bind:clientWidth={width} role="img" aria-label={t("{label} over the last minute, now {at} {unit}", { label, at: values.at(-1) ?? 0, unit })}
  onpointermove={move} onpointerleave={() => (at = null)}>
  <svg {width} {height} aria-hidden="true">
    <line x1="4" x2={width - 4} y1={height - 4} y2={height - 4} class="base" />
    <defs><linearGradient id="fade" x1="0" y1="0" x2="0" y2="1"><stop stop-color="var(--brass)" stop-opacity="0.32" /><stop offset="1" stop-color="var(--brass)" stop-opacity="0" /></linearGradient></defs>
    <path d={area} class="area" />
    <path d={line} />
    {#if at !== null}
      <line x1={x(at)} x2={x(at)} y1="0" y2={height} class="cross" />
      <circle cx={x(at)} cy={y(values[at] ?? 0)} r="4" />
    {/if}
  </svg>
  {#if at !== null}
    <span class="tip small number" style:left="{Math.max(60, Math.min(width - 60, x(at)))}px">
      <strong>{num(values[at] ?? 0, Number.isInteger(values[at]) ? 0 : 1)} {unit}</strong> · {t("{count} s ago", { count: (values.length - 1 - at) * every })}
    </span>
  {/if}
</div>

<style>
  .spark { position: relative; height: 64px; min-width: 0; }
  svg { display: block; position: absolute; }
  path { fill: none; stroke: var(--brass); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
  .area { fill: url(#fade); stroke: none; }
  .base, .cross { stroke: var(--line); }
  .cross { stroke: var(--edge); }
  circle { fill: var(--brass); stroke: var(--card); stroke-width: 2; }
  .tip {
    position: absolute; bottom: calc(100% + 2px); translate: -50% 0; padding: 0.1875rem 0.75rem; white-space: nowrap;
    border-radius: 1rem; background: var(--ink); color: var(--card); pointer-events: none;
  }
</style>
