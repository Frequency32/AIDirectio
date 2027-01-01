<script lang="ts">
  import { say, t } from "../lib/language.svelte";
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
  <h1>{t("Away from Home")}</h1>
  {#if real}
    <p>{t("At first, your AI can only be used on this computer. The first step to using it from anywhere is to find the safest way in.")}</p>
  {:else}
    <p>{t("Use your AI from anywhere, without letting anyone else in. This is the path every message takes:")}</p>
    <ReachLine large />
  {/if}

  <section class="card stack">
    <h2>{t("Find the Best Way In")}</h2>
    <div class="stack" aria-live="polite">
      {#if failed}<Notice tone="look" title={t("The Check Didn't Work")} text={t("Try again. If it keeps happening, restart AIDirectio.")} />{/if}
      {#if checking}
        <p>{t("Asking your router and the outside server. This takes a few seconds.")}</p>
        <progress aria-label={t("Checking")}></progress>
      {:else if result}
        <Notice tone={result.tone} title={t(result.title)} text={t(result.text)} />
        {#if home === "unsure" && report?.outside}
          <form class="stack tight" onsubmit={compare}>
            <label for="router"><strong>{t("Want to Know for Sure?")}</strong></label>
            <p>{say(t("Open your router's own page, look for its internet or WAN address (IPv4), and type it here."), report.gateway && t("The page is often at {gateway}.", { gateway: report.gateway }), t("What you type stays on this computer."))}</p>
            <div class="row"><input class="field address" id="router" bind:value={typed} placeholder={t("For example 100.64.3.2")} autocomplete="off" required /><button class="button">{t("Compare")}</button></div>
            {#if wrong}<p class="look">{t("That isn't an IPv4 address. It has four numbers with dots between them.")}</p>{/if}
          </form>
        {/if}
        {#if answered && report}
          <details>
            <summary>{t("Show the Details")}</summary>
            <dl>
              <dt>{t("Address Seen from Outside")}</dt><dd class="number">{report.outside ?? t("Unknown")}</dd>
              <dt>{t("Address Your Router Has")}</dt><dd class="number">{report.router ?? (home === "unsure" ? t("It didn't answer") : t("None it would tell"))}</dd>
              <dt>{t("IPv6 on This Computer")}</dt><dd>{report.ipv6 ? t("Yes") : t("No")}</dd>
              <dt>{t("UPnP on Your Router")}</dt><dd>{report.upnp ? t("On") : t("Not found")}</dd>
            </dl>
            {#if report.upnp}<p class="small soft">{t("With UPnP, any program in your home can open ports on your router by itself. AIDirectio only used it to ask for the address. If you don't need it for games or video calls, turning it off is safer.")}</p>{/if}
          </details>
        {/if}
      {:else}
        <p>{t("We'll ask your router for its internet address, then ask one outside server which address it sees. That server, api.ipify.org, learns your home's internet address, as every website you visit does. We don't tell it anything else, and nothing is saved or changed.")}</p>
      {/if}
    </div>
    {#if !checking}
      <div class="row">
        {#if !real && result}<button class="button main">{t("Set Up Tailscale")}</button>{#if home === "own"}<button class="button">{t("Set Up WireGuard")}</button>{/if}{/if}
        <button class={["button", { main: !result }]} onclick={check}>{result ? t("Check Again") : t("Check My Connection")}</button>
      </div>
    {/if}
    {#if result && !real}
      <p class="small soft">{t("Tailscale needs a free account. It can't read your chats, but it does see your devices' names and when they connect.")}</p>
      <Preview options={samples} bind:chosen={sample} />
    {/if}
  </section>

  {#if real}
    <section class="card stack"><Tailscale /></section>
    <section class="card row apart">
      <div class="stack tight"><h2>{t("Then Add Your Phone")}</h2><p>{t("Scan a code with your phone and approve it here. Until then, your AI stays closed to every other device.")}</p></div>
      <a class="button" href="#/devices">{t("Open Devices")}</a>
    </section>
  {:else}
    <section class="card row apart">
      <div class="stack tight"><h2>{t("Then Add Your Phone")}</h2><p>{t("Scan a code with your phone and approve it here. It takes one scan per device.")}</p></div>
      <a class="button" href="#/devices">{t("Add a Device")}</a>
    </section>
  {/if}
</div>

<style>
  .address { width: 15rem; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.375rem 1.5rem; padding: 0.75rem 0; }
  dt { color: var(--soft); }
</style>
