<script lang="ts">
  import { CATHEDRAL, DOOR, SMALL, SMALL_DOOR } from "./cathedral";

  // The mark of AIDirectio: a cathedral with a lit door. `awake`: the light breathes while the AI works.
  // `plain`: without the medallion, where the ground is lacquer already.
  let { size = 28, awake = false, plain = false }: { size?: number; awake?: boolean; plain?: boolean } = $props();
  const small = $derived(size < 64);
</script>

<svg class={["house", { awake }]} width={size} height={size} viewBox={plain ? "0 -4 64 64" : "-14 -18 92 92"} aria-hidden="true">
  <defs>
    <linearGradient id="brass" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="48" y2="60"><stop stop-color="#fbf0cf" /><stop offset="0.45" stop-color="#d8b873" /><stop offset="1" stop-color="#98742f" /></linearGradient>
    <radialGradient id="ground" cy="0.35" r="0.75"><stop stop-color="#23604b" /><stop offset="0.6" stop-color="#0f3227" /><stop offset="1" stop-color="#071712" /></radialGradient>
    <radialGradient id="glow"><stop stop-color="#ffd98a" stop-opacity="0.75" /><stop offset="1" stop-color="#ffd98a" stop-opacity="0" /></radialGradient>
  </defs>
  {#if !plain}<circle cx="32" cy="28" r="45" fill="url(#ground)" /><circle cx="32" cy="28" r="42.5" fill="none" stroke="url(#brass)" />{/if}
  <circle class="glow" cx="32" cy="43" r="19" fill="url(#glow)" />
  <path d={small ? SMALL : CATHEDRAL} fill="url(#brass)" fill-rule="evenodd" />
  <path d={small ? SMALL_DOOR : DOOR} fill="#ffe6ae" />
</svg>

<style>
  .house { flex: none; overflow: visible; }
  .glow { transform-origin: 32px 43px; opacity: 0.6; }
  @media (prefers-reduced-motion: no-preference) {
    .awake .glow { animation: breathe 2.6s ease-in-out infinite; }
  }
  @keyframes breathe { 50% { opacity: 1; scale: 1.35; } }
</style>
