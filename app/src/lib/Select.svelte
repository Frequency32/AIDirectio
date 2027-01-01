<script lang="ts" module>
  /** `note` is a second, quieter line. `lang` tells which language the name is in. */
  export type Choice = { value: string; name: string; note?: string; lang?: string };
</script>

<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { onDestroy, tick } from "svelte";

  // One of several, from a list in our own look: the system's looks foreign and can't be changed. It behaves like the
  // system's does: arrows, Home, End, the first letters, Enter, Esc. `columns` puts a long list beside itself, and then
  // a first choice with `apart` stands alone above the others.
  let { value, choices, choose, id, label, help, disabled = false, columns = 1, apart = false }: {
    value: string; choices: Choice[]; choose: (value: string) => unknown; id?: string; label?: string; help?: string; disabled?: boolean; columns?: 1 | 2; apart?: boolean;
  } = $props();
  const own = $props.id();
  const GAP = 6, EDGE = 12;
  let open = $state(false);
  let at = $state(0);
  let button: HTMLButtonElement;
  let panel = $state<HTMLElement>();
  let place = $state("");
  let typed = "", since = 0;
  const now = $derived(choices.find((one) => one.value === value));
  const rows = $derived(Math.ceil((choices.length - (apart ? 1 : 0)) / columns));

  const look = () => panel?.querySelector(`#${CSS.escape(`${own}-${at}`)}`)?.scrollIntoView?.({ block: "nearest" });
  /** Below the field, or above it if there is more room. */
  function settle() {
    if (!panel) return;
    const field = button.getBoundingClientRect();
    const wide = Math.min(Math.max(field.width, columns > 1 ? 544 : 224), innerWidth - 2 * EDGE);
    // In line with the field's left edge, or with its right one if there is no room.
    const left = field.left + wide <= innerWidth - EDGE ? field.left : Math.max(EDGE, field.right - wide);
    panel.style.width = `${wide}px`;
    const below = innerHeight - field.bottom - GAP - EDGE, above = field.top - GAP - EDGE;
    const up = panel.scrollHeight + 2 > below && above > below;
    place = `left:${left}px;width:${wide}px;max-height:${Math.max(up ? above : below, 96)}px;${up ? `bottom:${innerHeight - field.top + GAP}px` : `top:${field.bottom + GAP}px`}`;
  }
  const outside = (event: Event) => { if (!(event.target instanceof Node && (button.contains(event.target) || panel?.contains(event.target)))) close(); };
  function listen(on: boolean) {
    const change = on ? addEventListener : removeEventListener;
    change("pointerdown", outside, true);
    change("scroll", outside, true);
    change("resize", close);
  }
  async function show() {
    if (open || disabled) return;
    at = Math.max(0, choices.findIndex((one) => one.value === value));
    open = true;
    listen(true);
    await tick();
    // Above everything else, so that no card cuts it off.
    panel?.showPopover?.();
    settle();
    await tick();
    look();
  }
  function close() { open = false; typed = ""; listen(false); }
  onDestroy(close);
  function pick(index: number) {
    const one = choices[index];
    close();
    button.focus();
    if (one && one.value !== value) choose(one.value);
  }

  function find(letter: string) {
    typed = Date.now() - since > 700 ? letter : typed + letter;
    since = Date.now();
    const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
    // The same letter again goes on to the next one.
    const same = [...typed].every((one) => one === typed[0]);
    const wanted = plain(same ? letter : typed), from = same ? at + 1 : at;
    const order = choices.map((_, index) => (from + index) % choices.length);
    const found = order.find((index) => plain(choices[index]!.name).startsWith(wanted)) ?? order.find((index) => plain(choices[index]!.note ?? "").startsWith(wanted));
    if (found !== undefined) at = found;
  }
  /** To the other column, as far as there is one. */
  const across = (step: number) => { const next = at + step * rows, first = apart ? 1 : 0; return columns > 1 && at >= first && next >= first && next < choices.length ? next : at; };
  async function key(event: KeyboardEvent) {
    if (event.ctrlKey || event.metaKey) return;
    const letter = event.key.length === 1 && event.key !== " ";
    if (!open) {
      if (!letter && !["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) return;
      event.preventDefault();
      await show();
      if (letter) { find(event.key); await tick(); look(); }
      return;
    }
    if (event.key === "Tab") return close();
    const last = choices.length - 1;
    if (event.key === "Escape") { event.stopPropagation(); close(); }
    else if (event.key === "Enter" || event.key === " ") pick(at);
    else if (event.key === "ArrowUp" && event.altKey) close();
    else if (event.key === "ArrowDown") at = Math.min(at + 1, last);
    else if (event.key === "ArrowUp") at = Math.max(at - 1, 0);
    else if (event.key === "ArrowRight") at = across(1);
    else if (event.key === "ArrowLeft") at = across(-1);
    else if (event.key === "Home") at = 0;
    else if (event.key === "End") at = last;
    else if (letter) find(event.key);
    else return;
    event.preventDefault();
    await tick();
    look();
  }
</script>

<button type="button" class="field select" role="combobox" {id} {disabled} bind:this={button} aria-label={label && now ? `${label}: ${[now.name, now.note].filter(Boolean).join(", ")}` : label}
  aria-haspopup="listbox" aria-expanded={open} aria-controls={open ? own : undefined} aria-activedescendant={open ? `${own}-${at}` : undefined} aria-describedby={help}
  onclick={() => (open ? close() : show())} onkeydown={key}>
  <span class="now"><span lang={now?.lang}>{now?.name ?? ""}</span>{#if now?.note}<span class="soft">{now.note}</span>{/if}</span>
  <ChevronDown size={18} strokeWidth={2} aria-hidden="true" />
</button>
{#if open}
  <div class={["panel", { two: columns > 1 }]} popover="manual" id={own} role="listbox" aria-label={label} tabindex="-1" bind:this={panel} style={place} style:--rows={rows}>
    {#each choices as one, index (one.value)}
      <!-- svelte-ignore a11y_click_events_have_key_events (the keys go to the button, which keeps the focus) -->
      <div class={["one", { at: at === index, apart: apart && index === 0 }]} id="{own}-{index}" role="option" tabindex="-1" aria-selected={one.value === value}
        onpointermove={() => (at = index)} onpointerdown={(event) => event.preventDefault()} onclick={() => pick(index)}>
        <span class="words"><span lang={one.lang}>{one.name}</span>{#if one.note}<span class="soft small">{one.note}</span>{/if}</span>
        {#if one.value === value}<Check size={18} strokeWidth={2.25} aria-hidden="true" />{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .select { display: flex; align-items: center; gap: 0.75rem; text-align: left; cursor: pointer; }
  .select:hover:not(:disabled), .select[aria-expanded="true"] { border-color: var(--brass); }
  .select:disabled { opacity: 0.5; cursor: not-allowed; }
  .select > :global(svg) { flex: none; color: var(--brass); }
  .select[aria-expanded="true"] > :global(svg) { rotate: 180deg; }
  .now { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .now .soft { margin-left: 0.625rem; }

  .panel {
    position: fixed; inset: auto; margin: 0; padding: 0.375rem; overflow-y: auto; overscroll-behavior: contain; outline: 0; color: var(--ink);
    border: 1px solid color-mix(in srgb, var(--brass) 45%, var(--line)); border-radius: 1.125rem; background: var(--raised); box-shadow: 0 1px 2px light-dark(#10201a14, #0006), 0 24px 48px -16px light-dark(#10201a52, #000);
  }
  .two { display: grid; grid-template-columns: 1fr 1fr; grid-auto-flow: column; grid-template-rows: auto repeat(var(--rows), auto); gap: 0 0.375rem; }
  .one { display: flex; align-items: center; gap: 0.75rem; min-height: 2.75rem; padding: 0.4375rem 0.875rem; border-radius: 0.8125rem; cursor: pointer; }
  .two .one { grid-row-end: span 1; min-height: 3.375rem; }
  .two .apart { grid-column: 1 / -1; grid-row: 1; }
  .apart { position: relative; margin-bottom: 0.8125rem; }
  .apart::after { content: ""; position: absolute; inset: auto 0.875rem -0.4375rem; border-top: 1px solid var(--line); }
  .at { background: var(--brass-wash); }
  .words { display: grid; flex: 1; min-width: 0; line-height: 1.35; overflow-wrap: anywhere; }
  .one > :global(svg) { flex: none; color: var(--brass); }
  .one[aria-selected="true"] .words > :first-child { font-weight: 650; }
  @media (prefers-reduced-motion: no-preference) {
    .select > :global(svg) { transition: rotate 200ms var(--out); }
    .panel { animation: unfold 160ms var(--out); }
    @keyframes unfold { from { opacity: 0; translate: 0 -0.375rem; } }
  }
  @media (forced-colors: active) { .at { outline: 2px solid Highlight; outline-offset: -2px; } }
</style>
