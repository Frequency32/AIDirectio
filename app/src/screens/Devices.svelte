<script lang="ts">
  import { onMount } from "svelte";
  import { real as desktop } from "../lib/computer";
  import { backend as usual, when, wrongName, type Backend, type Code, type Known, type Stage, type WebPage } from "../lib/devices";
  import { door } from "../lib/door.svelte";
  import Popup from "../lib/Popup.svelte";
  import QrCode from "../lib/QrCode.svelte";
  import Notice from "../lib/Notice.svelte";
  import { explainProblem } from "../lib/ollama";
  import type { State as Network } from "../lib/tailscale";
  import Update from "../lib/Update.svelte";
  import { updates as shared, type Updates } from "../lib/updates.svelte";

  let { backend = usual, pause = 1000, updates = shared }: { backend?: Backend; pause?: number; updates?: Updates } = $props();
  let network = $state.raw<Network | undefined>();
  let ready = $state(true);
  let known = $state.raw<Known[]>([]);
  let working = $state<"opening" | "closing" | "checking" | null>(null);
  let problem = $state<[string, string] | undefined>();
  let name = $state("home");
  let code = $state.raw<Code | undefined>();
  let web = $state.raw<WebPage | undefined>();
  let webFailed = $state(false);
  let stage = $state.raw<Stage>({ stage: "none" });
  let added = $state(false);
  let deciding = $state(false);
  let removing = $state("");
  let closing = $state(false);
  let noPage = $state(false);
  const wrong = $derived(wrongName(name));
  const asked = $derived(stage.stage === "asked" ? stage : undefined);

  async function look() {
    try {
      [network, ready] = await Promise.all([backend.network(), backend.ready()]);
      if (desktop) door.open = network.open;
      if (ready) known = await backend.devices();
      if (code) await follow();
    } catch (error) {
      if (!working) problem = explainProblem(error);
    }
  }
  /** Follows the pairing while its code is on the screen. */
  async function follow() {
    if (deciding) return;
    const now = await backend.stage();
    if (deciding || !code) return;
    if (now.stage === "none") {
      code = undefined;
      problem = explainProblem("code-over");
    }
    stage = now;
  }
  onMount(() => {
    let timer: ReturnType<typeof setTimeout>;
    let gone = false;
    const again = async () => {
      if (!working && !updates.working) await look();
      if (!gone) timer = setTimeout(again, pause);
    };
    void again();
    // A code nobody looks at must not go on working.
    return () => { gone = true; clearTimeout(timer); if (code) void backend.cancel().catch(() => {}); };
  });
  async function run(job: () => Promise<unknown>) {
    problem = undefined;
    added = false;
    try {
      await job();
      return true;
    } catch (error) {
      if (error === "no-certificate") noPage = true;
      problem = explainProblem(error);
      return false;
    }
  }
  async function change(what: typeof working, job: () => Promise<unknown>) {
    working = what;
    closing = noPage = false;
    await run(job);
    working = null;
    await look();
  }
  const check = () => change("checking", async () => { if (!(await backend.check())) throw "no-certificate"; });
  const begin = () => run(async () => { const now = await backend.begin(); stage = { stage: "shown", seconds: 300 }; code = now; });
  const showWeb = () => run(async () => { webFailed = false; web = await backend.webPage(); });
  const openWeb = async () => { webFailed = !(await backend.openWebPage().catch(() => false)); };
  async function decide(yes: boolean) {
    deciding = true;
    const number = asked!.number;
    const fine = await run(() => (yes ? backend.allow(number) : backend.cancel()));
    code = undefined;
    stage = { stage: "none" };
    deciding = false;
    added = yes && fine;
    await look();
  }
  const time = (seconds: number) => (seconds >= 120 ? `${Math.round(seconds / 60)} more minutes` : `${seconds} more seconds`);
  const cancel = () => { code = undefined; stage = { stage: "none" }; return run(backend.cancel); };
  async function share(id: string, box: HTMLInputElement) {
    await run(() => backend.share(id, box.checked));
    await look();
    // Shows what is true, also if it didn't work.
    box.checked = known.some((one) => one.id === id && one.chats);
  }
  const remove = (id: string) => { removing = ""; return run(() => backend.remove(id)).then(look); };
</script>

<div class="stack wide arrive">
  <div class="row apart"><h1>Devices</h1>{#if network?.open && !code && !working && !noPage}
    <div class="row"><button class="button main" onclick={begin}>Add a Device</button>{#if ready && !updates.working}<button class="button" onclick={showWeb}>Access through Web</button>{/if}</div>
  {/if}</div>
  {#if web && network?.open}
    <Popup title="Access through Web" close={() => (web = undefined)}>
      <p class="soft">Scan this with a device in your Tailscale network. A new one still has to be added here.</p>
      <QrCode path={web.path} side={web.side} label="QR code that opens the web page for your devices" />
      <button class="link" role="link" onclick={openWeb}>{web.address}</button>
      {#if webFailed}<p class="look" role="alert">Your browser didn't open. Type this address there.</p>{/if}
    </Popup>
  {/if}
  <div class="stack" aria-live="polite">
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if added}<Notice tone="private" title="Your Device Is Added" text="It can chat with your AI now, also when you're away from home." />{/if}

    {#if !network}
      <p class="soft">Looking at your private network…</p>
    {:else if working}
      <section class="card stack">
        <h2>{working === "closing" ? "Closing the Door" : "Opening the Door for Your Devices"}</h2>
        <p>{working === "checking" ? "Opening your private page once, to see whether it works. This can take a minute." : `Type your password in the window that opens.${working === "opening" ? " Then Tailscale gets the certificate, which can take a minute or two." : ""}`}</p>
        <progress aria-label="Working"></progress>
      </section>
    {:else if !ready || updates.working}
      <Update {updates} ended={look}>
      <section class="card stack"><h2>First, Your AI Needs to Be Ready</h2><p>Install Ollama in Engines and Models. Then come back.</p><div><a class="button main" href="#/models">Open Engines and Models</a></div></section>
      </Update>
    {:else if network.stage !== "connected"}
      <section class="card stack"><h2>First, Connect Tailscale</h2><p>Your devices reach this computer through your private Tailscale network. It isn't connected yet.</p><div><a class="button main" href="#/away">Open Away from Home</a></div></section>
    {:else if !network.ours}
      <section class="card stack"><h2>Your Own Tailscale</h2><p>You installed Tailscale yourself. To let devices in safely, AIDirectio would have to change its settings, and it never does that to a Tailscale of yours. For now, adding devices works only with a Tailscale that AIDirectio installed.</p></section>
    {:else if !network.open}
      <section class="card stack">
        <h2>Let Your Devices In</h2>
        <p>Your devices open a private page of this computer in their web browser. Only devices in your Tailscale network can reach it, and only those you allow here can chat.</p>
        <h3>1. Choose a Name</h3>
        <p>Browsers trust the page because of a certificate, and every certificate is on a public list for good. So this name and your network's name become public. Nobody can connect because of that, and your chats aren't on the list. Pick a name that says nothing about you.</p>
        <label class="stack tight"><strong>Name of This Computer</strong><input class="field name" bind:value={name} autocomplete="off" spellcheck="false" maxlength="30" /></label>
        {#if wrong}<p class="look">{wrong}</p>{/if}
        <h3>2. Allow Certificates</h3>
        {#if network.certificates}
          <p>Your Tailscale network allows certificates.</p>
        {:else}
          <p>On Tailscale's page, scroll down to HTTPS Certificates and choose Enable HTTPS. This screen notices it by itself.</p>
          <div><button class="button" onclick={() => run(async () => { if (!(await backend.openCertificates())) throw "no-sign-in-page"; })}>Open Tailscale's Page</button></div>
        {/if}
        <h3>3. Open the Door</h3>
        <p>First, a firewall rule closes every other program on this computer to your private network. Then Tailscale may hand out AIDirectio's page, and nothing else.</p>
        <div><button class="button main" disabled={!network.certificates || !!wrong} onclick={() => change("opening", () => backend.open(name))}>Let My Devices In</button></div>
      </section>
    {:else if noPage}
      <div><button class="button main" onclick={check}>Check Again</button></div>
    {:else if asked}
      <section class="card stack">
        <h2>Is This Your Device?</h2>
        <p><strong>{asked.name}</strong> wants to connect. Check that it shows the same number:</p>
        <p class="code number">{asked.number.slice(0, 3)} {asked.number.slice(3)}</p>
        <div class="row"><button class="button" disabled={deciding} onclick={() => decide(false)}>No, Refuse It</button><button class="button main" disabled={deciding} onclick={() => decide(true)}>Yes, Allow It</button></div>
      </section>
    {:else if code}
      <section class="card add">
        <QrCode path={code.path} side={code.side} label="QR code for your device" />
        <div class="stack">
          <h2>Scan This with Your Device's Camera</h2>
          <p>Tailscale has to be connected on that device, with the same account. Open the link in its usual browser, not in a private tab. If AIDirectio is installed there already, open it and choose Scan the Code.</p>
          <p>The code works once{stage.stage === "shown" ? `, for ${time(stage.seconds)}` : ""}. Show it only to the device you're adding.</p>
          <details>
            <summary>No Camera? Type a Code Instead</summary>
            <div class="stack typed">
              <p>On that device, open <strong class="address">{code.address}</strong> in the browser, choose Type the Code, and enter:</p>
              <p class="code number small-code">{code.typed.match(/.{1,4}/g)?.join(" ")}</p>
            </div>
          </details>
          <div><button class="button" onclick={cancel}>Cancel</button></div>
        </div>
      </section>
    {/if}
  </div>

  {#if network && ready && (network.open || known.length)}
    <section class="card stack">
      <h2>Allowed to Chat</h2>
      <p class="soft">These devices can chat with the engine you chose here. Only this computer can install models or change settings.</p>
      <p class="soft">A device that may see saved chats can also rename and delete them, and its own chats are saved here, encrypted. That works while you're logged in and AIDirectio is open on this computer.</p>
      <ul class="list">
        {#each known as one (one.id)}
          <li class="row apart">
            <div><strong>{one.name}</strong><br /><span class="soft">Connected {when(one.seen)} · Added {when(one.added)}</span>
              <label class="row share"><input type="checkbox" checked={one.chats} onchange={(event) => share(one.id, event.currentTarget)} /> May See Saved Chats</label></div>
            {#if removing === one.id}
              <div class="row"><span>It loses access at once.</span><button class="button" onclick={() => (removing = "")}>Keep</button>
                <button class="button risky" onclick={() => remove(one.id)}>Remove Access</button></div>
            {:else}<button class="button" onclick={() => (removing = one.id)}>Remove…</button>{/if}
          </li>
        {:else}<li class="soft">No devices yet. Only this computer can use your AI.</li>{/each}
      </ul>
    </section>
  {/if}
  {#if network?.open && !working}
    <section class="card stack">
      <h2>Close the Door</h2>
      <p>No device can reach this computer any more, until you open the door again. The devices above stay on the list.</p>
      {#if closing}
        <div class="row"><button class="button" onclick={() => (closing = false)}>Keep It Open</button><button class="button risky" onclick={() => change("closing", backend.close)}>Close It Now</button></div>
      {:else}<div><button class="button" onclick={() => (closing = true)}>Close It…</button></div>{/if}
    </section>
  {/if}
</div>

<style>
  .add { display: grid; grid-template-columns: auto 1fr; gap: 1.5rem; align-items: center; }
  .link { min-height: 2.75rem; padding: 0.25rem 0.5rem; border: 0; border-radius: 0.5rem; background: none; color: var(--private); font-weight: 600; text-decoration: underline; text-underline-offset: 0.2em; overflow-wrap: anywhere; cursor: pointer; }
  .code { justify-self: start; padding: 0.75rem 1.75rem; border: 1px solid var(--brass); border-radius: 1rem; background: var(--brass-wash); font-size: 2.5rem; font-weight: 600; letter-spacing: 0.1em; line-height: 1.2; }
  .code.small-code { max-width: 22rem; font-size: 1.375rem; }
  .address { overflow-wrap: anywhere; user-select: text; }
  .typed { padding-top: 0.75rem; }
  .name { max-width: 20rem; }
  .share { margin-top: 0.5rem; }
  @media (max-width: 640px) { .add { grid-template-columns: 1fr; } }
</style>
