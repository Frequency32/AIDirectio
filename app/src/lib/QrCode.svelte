<script lang="ts">
  let { path, side, label }: { path: string; side: number; label: string } = $props();
</script>

<!-- Black on white in both looks, because not every camera reads it the other way round. -->
<svg viewBox="-4 -4 {side + 8} {side + 8}" role="img" aria-label={label} shape-rendering="crispEdges"><path d={path} /></svg>

<style>
  svg { width: 15rem; height: 15rem; max-width: 100%; background: #fff; fill: #000; border: 1px solid var(--line); border-radius: 0.75rem; }
</style>
