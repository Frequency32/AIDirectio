<script lang="ts">
  import { say, t } from "./language.svelte";
  import { onMount } from "svelte";
  import Notice from "./Notice.svelte";
  import { explainProblem } from "./ollama";
  import { backend as usual, SAFETY, type Backend, type State } from "./tailscale";

  let { backend = usual, pause = 2000 }: { backend?: Backend; pause?: number } = $props();
  let found = $state.raw<State | undefined>();
  let working = $state<"setting-up" | "removing" | null>(null);
  let problem = $state<[string, string] | undefined>();
  let asking = $state(false);
  // The page to sign in opens by itself only once, and only after a click here.
  let mayOpen = false;
  const stage = $derived(found?.stage);

  async function look() {
    const now = await backend.look().catch(() => undefined);
    if (now) found = now;
    if (now?.stage === "waiting" && mayOpen) {
      mayOpen = false;
      await open();
    }
  }
  async function open() {
    problem = (await backend.openSignIn().catch(() => false)) ? undefined : explainProblem("no-sign-in-page");
  }
  onMount(() => {
    let timer: ReturnType<typeof setTimeout>;
    let gone = false;
    const again = async () => {
      await look();
      if (!gone) timer = setTimeout(again, pause);
    };
    void again();
    return () => { gone = true; clearTimeout(timer); };
  });
  async function run(what: typeof working, job: () => Promise<void>) {
    working = what;
    problem = undefined;
    asking = false;
    try {
      await job();
    } catch (error) {
      mayOpen = false;
      problem = explainProblem(error);
    }
    await look();
    working = null;
  }
  async function openConsole() {
    problem = (await backend.openConsole().catch(() => false)) ? undefined : explainProblem("no-browser");
  }
  const setUp = () => { mayOpen = true; return run("setting-up", backend.setUp); };
  const remove = () => run("removing", backend.remove);
</script>

<h2>{t("Set Up Tailscale")}</h2>
<div class="stack" aria-live="polite">
  {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
  {#if !found}
    <p class="soft">{t("Looking for Tailscale…")}</p>
  {:else if stage === "waiting" && working !== "removing"}
    <p><strong>{t("Sign in on the page in your web browser.")}</strong> {t("It belongs to Tailscale. AIDirectio never sees your password. This screen goes on by itself when you're done.")}</p>
    <p class="soft">{t("Protect the account you sign in with by two-step verification. Whoever gets into it can add devices to your private network.")}</p>
    <div class="row"><button class="button" onclick={open}>{t("Open the Page Again")}</button></div>
  {:else if working}
    <p>{say(t("Type your password in the window that opens."), working === "setting-up" && stage === "missing" && t("Installing then takes up to a few minutes."))}</p>
    <progress aria-label={working === "removing" ? t("Removing") : t("Setting up")}></progress>
  {:else if stage === "missing"}
    <p>{t("Tailscale connects your own devices in a private, encrypted network. It works on every kind of connection and opens nothing on your router.")}</p>
    <h3>{t("What Changes on Your Computer")}</h3>
    <ul class="stack tight">
      <li>{t("Tailscale's official package is installed. Your system checks that it's genuine, and updates it from then on.")}</li>
      <li>{t("Tailscale starts with your computer. No other device can connect to this computer through it for now.")}</li>
      <li>{t("Tailscale's own log isn't sent to its makers.")}</li>
    </ul>
    <p>{t("You need a free Tailscale account, which you can create on the next page. Tailscale can't read your chats, but it learns your devices' names, their internet addresses and when they connect.")}</p>
    <div><button class="button main" onclick={setUp}>{t("Install Tailscale")}</button></div>
  {:else if stage === "connected"}
    <Notice tone="private" title={t("This Computer Is in Your Private Network")} text={found.account ? t("Signed in as {account}.", { account: found.account }) : t("Tailscale is connected.")} />
    {#if found.open}
      <p>{t("Other devices can reach AIDirectio's private page, and nothing else on this computer. Only devices you allowed can chat.")}</p>
    {:else if found.closed}
      <p>{t("It accepts nothing from other devices yet, not even from yours. That changes only when you let your devices in.")}</p>
    {:else if found.closed === false}
      <p>{t("Your other devices in this network can connect to programs on this computer. You or another program set it up like this, so AIDirectio leaves it as it is.")}</p>
    {/if}
    <h3>{t("Your Other Devices")}</h3>
    {#if found.devices.length}
      <ul class="list">
        {#each found.devices as device (device.name)}
          <li class="row apart"><span><strong>{device.name}</strong> <span class="soft small">{device.online ? t("Online") : t("Offline")}</span></span><span class={["small", device.safety === "quantum-safe" ? "private" : device.safety === "ordinary" ? "look" : "soft"]}>{t(SAFETY[device.safety])}</span></li>
        {/each}
      </ul>
    {:else}
      <p>{t("None yet. Install the Tailscale app on your phone and sign in with the same account. It then appears here.")}</p>
    {/if}
  {:else if stage === "approval"}
    <Notice tone="look" title={t("This Computer Needs Approval")} text={t("Your Tailscale network asks for new devices to be allowed first. Do that on Tailscale's website. This screen goes on by itself.")} />
  {:else if stage === "starting"}
    <p>{t("Tailscale is connecting…")}</p>
    <progress aria-label={t("Connecting")}></progress>
  {:else}
    <p>{stage === "paused" ? t("Tailscale is installed and signed in, but switched off.") : stage === "off" ? t("Tailscale is installed, but it isn't running.") : t("Tailscale is installed. Next, sign in on its own page in your web browser.")}</p>
    <div><button class="button main" onclick={setUp}>{stage === "signed-out" ? t("Sign In") : t("Turn It On")}</button></div>
  {/if}
  {#if found?.outdated && found.version && !working}
    <Notice tone="look" title={t("Tailscale Needs an Update")} text={t("You have version {version}. Quantum-safe connections need 1.106.5 or newer. Install your system's updates, then come back.", { version: found.version })} />
  {/if}
  {#if found && stage !== "missing" && !working}
    {#if found.ours && asking}
      <p>{t("Remove Tailscale? This computer leaves your private network. Your system asks for your password. Your Tailscale account stays, and you can delete it on Tailscale's website.")}</p>
      <div class="row">
        <button class="button" onclick={() => (asking = false)}>{t("Keep It")}</button>
        <button class="button risky" onclick={remove}>{t("Remove Tailscale")}</button>
      </div>
    {:else}
      <div class="row">
        <button class="button" onclick={openConsole}>{t("Open Tailscale Console")}</button>
        {#if found.ours}<button class="button" onclick={() => (asking = true)}>{t("Remove Tailscale…")}</button>{/if}
      </div>
    {/if}
  {/if}
</div>
