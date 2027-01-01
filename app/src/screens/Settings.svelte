<script lang="ts">
  import { say, t, w } from "../lib/language.svelte";
  import { session } from "../lib/chat.svelte";
  import Notice from "../lib/Notice.svelte";
  import { look as kept, useLook, type Look } from "../lib/look";
  import { onMount, tick } from "svelte";
  import { real } from "../lib/computer";
  import { explainProblem } from "../lib/ollama";
  import { invoke } from "@tauri-apps/api/core";
  import { updates } from "../lib/updates.svelte";
  import Language from "../lib/Language.svelte";
  import Log from "../lib/Log.svelte";
  const styles = [["", w("Same as system")], ["light", w("Light")], ["dark", w("Dark")]] as const;
  let look = $state<Look>(kept());
  let word = $state("");
  let asking = $state(false);
  let deleting = $state<"" | "deleting" | "deleted">("");
  let stuck = $state<[string, string] | undefined>();
  let early = $state(false);
  let after = $state<"stay" | "exit">("stay");
  let icon = $state(true);
  let field = $state<HTMLInputElement>();
  let refused = $state<[string, string] | undefined>();
  let chats = $state<"" | "asking" | "deleting" | "deleted">("");
  let problem = $state<[string, string] | undefined>();
  let looks = $state(true);
  let version = $state("");
  let checking = $state(false);
  let checked = $state(false);
  let answer = $state<HTMLElement>();
  let log = $state(false);
  onMount(async () => {
    if (!real) return;
    version = await invoke<string>("app_version").catch(() => "");
    looks = await invoke<boolean>("looks_for_updates").catch(() => true);
    early = await invoke<boolean>("starts_at_login").catch(() => false);
    const closing = await invoke<{ exits: boolean; icon: boolean }>("after_closing").catch(() => ({ exits: false, icon: true }));
    after = closing.exits ? "exit" : "stay";
    icon = closing.icon;
  });
  async function changeStart() {
    refused = undefined;
    if (real) await invoke("start_at_login", { yes: early }).catch(() => {
      early = !early;
      refused = unsaved;
    });
  }
  const unsaved: [string, string] = [w("That Couldn't Be Saved"), w("Your disk may be full or not writable. Free some space, then try again.")];
  async function changeClosing() {
    refused = undefined;
    if (real) await invoke("exit_after_closing", { yes: after === "exit" }).catch(() => {
      after = after === "exit" ? "stay" : "exit";
      refused = unsaved;
    });
  }
  async function deleteEverything() {
    deleting = "deleting";
    stuck = undefined;
    try {
      if (real) await invoke("delete_everything");
      deleting = "deleted";
      if (!real) return;
      // What the page itself keeps, such as the look.
      try { localStorage.clear(); } catch { /* Then there is nothing. */ }
      await invoke("restart_app");
    } catch (error) {
      // What needs the password comes first.
      stuck = error === "no-password" ? [t("Your Password Is Needed"), t("The password window was closed, or the password wasn't accepted. Nothing was deleted.")] : explainProblem(error);
      deleting = "";
      await tick();
      if (field) ready(field);
    }
  }
  async function change() {
    if (!real) return;
    await invoke("look_for_updates", { yes: looks }).catch(() => { looks = !looks; });
    await updates.ask();
  }
  async function check() {
    checking = true;
    checked = false;
    await updates.ask(true, true);
    checking = false;
    checked = true;
    // It may be below the edge of the window.
    await tick();
    answer?.scrollIntoView?.({ block: "nearest" });
  }
  const answers = {
    current: w("You have the newest version."),
    nothing: w("You have the newest version."),
    off: w("You have the newest version."),
    "by-hand": w("This AIDirectio wasn't installed from a package, so it can't be updated here."),
    unknown: w("GitHub couldn't be reached. Check your internet connection, then try again."),
  };
  async function deleteChats() {
    chats = "deleting";
    problem = undefined;
    try {
      await session.removeAll();
      chats = "deleted";
    } catch (error) {
      problem = explainProblem(error);
      chats = "";
    }
  }
  // The question may be below the edge of the window.
  function ready(field: HTMLElement) {
    field.focus({ preventScroll: true });
    field.closest("section")?.scrollIntoView?.({ block: "end" });
  }
  $effect(() => useLook(look));
</script>

<div class="stack wide arrive">
  <h1>{t("Settings")}</h1>
  <section class="card stack">
    <h2>{t("Appearance")}</h2>
    <div class="looks">
      {#each styles as [value, name]}
        <label class="look-card"><span class={["sample", value]} aria-hidden="true"><i></i><b></b></span><span class="row"><input type="radio" name="look" {value} bind:group={look} /> {t(name)}</span></label>
      {/each}
    </div>
  </section>
  <section class="card stack">
    <h2>{t("Language")}</h2>
    <Language />
  </section>
  <section class="card stack">
    <h2>{t("Running")}</h2>
    <label class="row"><input type="checkbox" bind:checked={early} onchange={changeStart} /> {t("Start AIDirectio when I log in")}</label>
    <p class="small soft">{say(icon ? t("Only its icon is then in the task bar.") : t("Its window then waits in the task bar."), t("Your devices can see saved chats without you opening it."))}</p>
    {#if refused}<Notice tone="look" title={t(refused[0])} text={t(refused[1])} />{/if}
    <fieldset class="stack tight">
      <legend>{t("When I Close the Window")}</legend>
      <label class="choice"><input type="radio" name="after" value="stay" bind:group={after} onchange={changeClosing} /><span><b>{t("Minimize to Task Bar")}</b><span class="small soft">{say(t("AIDirectio goes on, and your devices can use it."), icon ? t("Click its icon in the task bar to open the window again.") : t("Your desktop doesn't show icons of running programs, so the window is minimized instead."))}</span></span></label>
      <label class="choice"><input type="radio" name="after" value="exit" bind:group={after} onchange={changeClosing} /><span><b>{t("Exit the Program")}</b><span class="small soft">{t("The engines and all services stop. Your devices can't chat until you open AIDirectio again, even after a restart. Tailscale goes on.")}</span></span></label>
    </fieldset>
    <div><button class="button" onclick={() => { if (real) void invoke("exit_program"); }}>{t("Exit the Program")}</button></div>
  </section>
  <section class="card stack">
    <h2>{t("Updates")}</h2>
    <div class="row between">
      <p>{version ? t("You have AIDirectio {version}.", { version }) : t("Is there a newer AIDirectio?")}</p>
      <button class="button" disabled={checking || !!updates.working} onclick={check}>{checking ? t("Asking GitHub…") : t("Check for Updates")}</button>
    </div>
    <div aria-live="polite" class="answer" bind:this={answer}>
      {#if checked && updates.news.state === "new"}
        <div class="row between"><p><strong>{t("AIDirectio {version} Is Ready.", { version: updates.news.version })}</strong> {t("It's signed by its maker.")}</p><button class="button main" disabled={!!updates.working || !!session.live} onclick={() => updates.renew()}>{t("Update")}</button></div>
      {:else if checked}<p>{t(answers[updates.news.state as keyof typeof answers] ?? "")}</p>{/if}
    </div>
    <label class="row"><input type="checkbox" bind:checked={looks} onchange={change} /> {t("Tell me about new versions of AIDirectio")}</label>
    <p class="small soft">{t("Once a day, AIDirectio asks GitHub for its newest version. GitHub sees this computer's internet address, as every website does, and nothing about you or your chats. New versions of the engines come with it.")}</p>
  </section>
  <section class="card stack">
    <h2>{t("Help")}</h2>
    <p>{t("If something doesn't work, the log helps to find out why. It holds no chats, keys or passwords, and names and internet addresses are taken out. It stays on this computer unless you give it to somebody.")}</p>
    <div><button class="button" onclick={() => (log = true)}>{t("Show Log")}</button></div>
  </section>
  <section class="card stack">
    <h2>{t("Chats")}</h2>
    <p>{t("Your chats are encrypted on this computer. The key is in your system's password store.")}</p>
    {#if problem}<Notice tone="look" title={problem[0]} text={problem[1]} />{/if}
    {#if chats === "deleted"}
      <p>{t("All chats and their key are deleted.")}</p>
    {:else if chats}
      <p>{t("This deletes every chat and the key. Copies in your backups can't be opened afterwards, unless the password store is in the backup too. It can't be undone.")}</p>
      <div class="row"><button class="button" disabled={chats === "deleting"} onclick={() => (chats = "")}>{t("Keep My Chats")}</button><button class="button risky" disabled={chats === "deleting"} onclick={deleteChats}>{t("Delete All Chats")}</button></div>
    {:else}
      <div><button class="button risky" onclick={() => (chats = "asking")}>{t("Delete All Chats…")}</button></div>
    {/if}
  </section>
  <section class="card stack">
    <h2>{t("Delete Everything")}</h2>
    {#if stuck}<Notice tone="look" title={stuck[0]} text={stuck[1]} />{/if}
    {#if deleting === "deleted"}
      <p>{real ? t("Everything is deleted. AIDirectio starts anew.") : t("In the real app, your chats, models, device access and settings would now be gone.")}</p>
    {:else if asking}
      <p>{t("This deletes all chats and their key, the engines, all models, device access and settings from this computer. It can't be undone. Your system asks for your password.")}</p>
      <p class="small soft">{t("Tailscale stays, and you can remove it under Away from Home. AIDirectio itself stays too, and starts anew afterwards.")}</p>
      <label class="stack tight">{t("Type {word} to confirm", { word: t("DELETE") })} <input class="field" bind:value={word} bind:this={field} {@attach ready} disabled={!!deleting} autocomplete="off" /></label>
      <div class="row"><button class="button" disabled={!!deleting} onclick={() => { asking = false; word = ""; stuck = undefined; }}>{t("Cancel")}</button><button class="button risky" disabled={word !== t("DELETE") || !!deleting} onclick={deleteEverything}>{deleting ? t("Deleting…") : t("Delete Everything")}</button></div>
    {:else}
      <p>{t("Remove all chats, engines, models, device access and settings from this computer.")}</p>
      <div><button class="button risky" onclick={() => (asking = true)}>{t("Delete Everything…")}</button></div>
    {/if}
  </section>
</div>
{#if log}<Log close={() => (log = false)} />{/if}

<style>
  .wide { max-width: 48rem; }
  .between { justify-content: space-between; }
  .card > label.row { min-height: 2.75rem; flex-wrap: nowrap; }
  fieldset { border: 0; margin: 0; padding: 0; min-width: 0; }
  legend { padding: 0 0 0.5rem; font-weight: 600; }
  .choice { display: flex; gap: 0.75rem; align-items: flex-start; padding: 0.875rem 1rem; border: 1px solid var(--line); border-radius: 1.125rem; background: var(--raised); cursor: pointer; }
  .choice:hover { border-color: var(--edge); }
  .answer { scroll-margin: 1rem; }
  .choice:has(:checked) { border-color: var(--brass); box-shadow: inset 0 0 0 1px var(--brass); }
  .choice input { flex: none; margin-top: 0.125rem; }
  .choice b { display: block; font-weight: 600; }
  .looks { display: grid; grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr)); gap: 1rem; }
  .look-card { display: grid; gap: 0.75rem; padding: 0.625rem 0.625rem 0.875rem; border: 1px solid var(--line); border-radius: 1.125rem; background: var(--raised); cursor: pointer; }
  .look-card:hover { border-color: var(--edge); }
  .look-card:has(:checked) { border-color: var(--brass); box-shadow: inset 0 0 0 1px var(--brass); }
  .look-card .row { padding-left: 0.375rem; }
  /* A tiny window in each look. */
  .sample { --a: #eff3ef; --b: #fff; position: relative; display: block; height: 6rem; border-radius: 0.75rem; overflow: hidden; background: var(--a); box-shadow: inset 0 0 0 1px var(--line); }
  .sample.dark { --a: #0a110e; --b: #192620; }
  .sample:not(.light, .dark) { background: linear-gradient(115deg, #eff3ef 62%, #0a110e 62%); }
  .sample::before { content: ""; position: absolute; inset: 0 76% 0 0; background: var(--lacquer); }
  .sample i, .sample b { position: absolute; left: 34%; height: 1.125rem; border-radius: 0.375rem; background: var(--b); box-shadow: 0 0 0 1px #7b8c8340; }
  .sample i { top: 1.25rem; right: 12%; } .sample b { top: 3.375rem; right: 42%; background: linear-gradient(#cfae6b, #a98645); box-shadow: none; }
</style>
