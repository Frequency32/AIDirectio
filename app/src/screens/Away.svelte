<script lang="ts">
  import { real as desktop } from "../lib/computer";
  import { backend as usual, HOMES, type Backend, type Home, type Report } from "../lib/connection";
  import Notice from "../lib/Notice.svelte";
  import Preview from "../lib/Preview.svelte";
  import ReachLine from "../lib/ReachLine.svelte";
  import Tailscale from "../lib/Tailscale.svelte";

  // `real`: only what is built already. Without it, the whole design with samples.
  let { real = desktop, backend = usual }: { real?: boolean; backend?: Backend } = $props();
  const samples = Object.entries(HOMES).map(([id, { name }]) => ({ id: id as Home, name }));
  let report = $state.raw<Report | undefined>();
  let checking = $state(false);
  let failed = $state(false);
  let typed = $state("");
  let wrong = $state(false);
  let sample = $state.raw(samples[0]!);
  const home = $derived(report && (real ? report.home : sample.id));
  const result = $derived(home && HOMES[home]);
  const answered = $derived(home && home !== "offline" && home !== "vpn");

  async function check() {
    checking = true;
    failed = wrong = false;
    typed = "";
    try {
      report = await backend.check();
    } catch {
      failed = true;
    }
    checking = false;
  }
  async function compare(event: SubmitEvent) {
    event.preventDefault();
    const router = typed.trim();
    try {
      report = { ...report!, home: await backend.compare(report!.outside!, router), router };
      wrong = false;
    } catch {
      wrong = true;
    }
  }
</script>

<div class="stack wide arrive">
  <h1>Away from Home</h1>
  {#if real}
    <p>At first, your AI can only be used on this computer. The first step to using it from anywhere is to find the safest way in.</p>
  {:else}
    <p>Use your AI from anywhere, without letting anyone else in. This is the path every message takes:</p>
    <ReachLine large />
  {/if}

  <section class="card stack">
    <h2>Find the Best Way In</h2>
    <div class="stack" aria-live="polite">
      {#if failed}<Notice tone="look" title="The Check Didn't Work" text="Try again. If it keeps happening, restart AIDirectio." />{/if}
      {#if checking}
        <p>Asking your router and the outside server. This takes a few seconds.</p>
        <progress aria-label="Checking"></progress>
      {:else if result}
        <Notice tone={result.tone} title={result.title} text={result.text} />
        {#if home === "unsure" && report?.outside}
          <form class="stack tight" onsubmit={compare}>
            <label for="router"><strong>Want to Know for Sure?</strong></label>
            <p>Open your router's own page{report.gateway ? ` (often at ${report.gateway})` : ""}, look for its internet or WAN address (IPv4), and type it here. It stays on this computer.</p>
            <div class="row"><input class="field address" id="router" bind:value={typed} placeholder="For example 100.64.3.2" autocomplete="off" required /><button class="button">Compare</button></div>
            {#if wrong}<p class="look">That isn't an IPv4 address. It has four numbers with dots between them.</p>{/if}
          </form>
        {/if}
        {#if answered && report}
          <details>
            <summary>Show the Details</summary>
            <dl>
              <dt>Address Seen from Outside</dt><dd class="number">{report.outside ?? "Unknown"}</dd>
              <dt>Address Your Router Has</dt><dd class="number">{report.router ?? (home === "unsure" ? "It didn't answer" : "None it would tell")}</dd>
              <dt>IPv6 on This Computer</dt><dd>{report.ipv6 ? "Yes" : "No"}</dd>
              <dt>UPnP on Your Router</dt><dd>{report.upnp ? "On" : "Not found"}</dd>
            </dl>
            {#if report.upnp}<p class="small soft">With UPnP, any program in your home can open ports on your router by itself. AIDirectio only used it to ask for the address. If you don't need it for games or video calls, turning it off is safer.</p>{/if}
          </details>
        {/if}
      {:else}
        <p>We'll ask your router for its internet address, then ask one outside server which address it sees. That server, api.ipify.org, learns your home's internet address, as every website you visit does. We don't tell it anything else, and nothing is saved or changed.</p>
      {/if}
    </div>
    {#if !checking}
      <div class="row">
        {#if !real && result}<button class="button main">Set Up Tailscale</button>{#if home === "own"}<button class="button">Set Up WireGuard</button>{/if}{/if}
        <button class={["button", { main: !result }]} onclick={check}>{result ? "Check Again" : "Check My Connection"}</button>
      </div>
    {/if}
    {#if result && !real}
      <p class="small soft">Tailscale needs a free account. It can't read your chats, but it does see your devices' names and when they connect.</p>
      <Preview options={samples} bind:chosen={sample} />
    {/if}
  </section>

  {#if real}
    <section class="card stack"><Tailscale /></section>
    <section class="card row apart">
      <div class="stack tight"><h2>Then Add Your Phone</h2><p>Scan a code with your phone and approve it here. Until then, your AI stays closed to every other device.</p></div>
      <a class="button" href="#/devices">Open Devices</a>
    </section>
  {:else}
    <section class="card row apart">
      <div class="stack tight"><h2>Then Add Your Phone</h2><p>Scan a code with your phone and approve it here. It takes one scan per device.</p></div>
      <a class="button" href="#/devices">Add a Device</a>
    </section>
  {/if}
</div>

<style>
  .address { width: 15rem; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.375rem 1.5rem; padding: 0.75rem 0; }
  dt { color: var(--soft); }
</style>
