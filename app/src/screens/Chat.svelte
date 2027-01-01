<script lang="ts">
  import Select from "../lib/Select.svelte";
  import { many, say, t } from "../lib/language.svelte";
  import HatGlasses from "@lucide/svelte/icons/hat-glasses";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import SendHorizontal from "@lucide/svelte/icons/send-horizontal";
  import Square from "@lucide/svelte/icons/square";
  import { onMount, tick } from "svelte";
  import { session as shared, type Session } from "../lib/chat.svelte";
  import Answer from "../lib/Answer.svelte";
  import House from "../lib/House.svelte";
  import { nav } from "../lib/nav.svelte";
  import Notice from "../lib/Notice.svelte";
  import { ENGINES } from "../lib/engines";
  import { explainProblem } from "../lib/ollama";
  import Update from "../lib/Update.svelte";
  import { updates as sharedUpdates, type Updates } from "../lib/updates.svelte";

  let { session = shared, updates = sharedUpdates }: { session?: Session; updates?: Updates } = $props();
  let draft = $state(nav.now.step === "hello" ? t("Hello, who are you?") : "");
  let deleting = $state(false);
  let naming = $state<string | null>(null);
  let words = $state("");
  let waiting: ReturnType<typeof setTimeout> | undefined;
  let messages: HTMLElement;
  const live = $derived(session.live && session.live.id === session.open?.id ? session.live : null);
  const problem = $derived(session.problem === null ? undefined : explainProblem(session.problem));
  const ready = $derived(session.models.length > 0);

  onMount(() => { void session.load().then(down); });
  async function down() {
    await tick();
    messages?.scrollTo?.({ top: messages.scrollHeight });
  }
  // Follow the answer, unless the user has scrolled up to read.
  $effect.pre(() => {
    void [live?.text, live?.thinking, session.open];
    if (messages && messages.scrollHeight - messages.scrollTop - messages.clientHeight < 80) void down();
  });

  async function send(event?: Event) {
    event?.preventDefault();
    const text = draft.trim();
    if (!text || session.live || session.sending || !ready) return;
    draft = "";
    if (!(await session.send(text))) draft = text;
    void down();
  }
  function typed(event: KeyboardEvent) {
    // Not while an input method is putting a word together.
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) void send(event);
  }
  function search() {
    clearTimeout(waiting);
    waiting = setTimeout(() => session.search(words), 200);
  }
  async function rename(event: SubmitEvent) {
    event.preventDefault();
    const name = naming?.trim();
    naming = null;
    if (name && session.open && name !== session.open.name) await session.rename(session.open.id, name);
  }
  const focus = (field: HTMLInputElement) => { field.focus(); field.select(); };
  async function show(id: string) {
    deleting = false;
    naming = null;
    await session.show(id);
    void down();
  }
</script>

<div class="chat">
  <aside>
    <button class="button" onclick={() => { deleting = false; naming = null; session.start(); }}><Plus size={18} aria-hidden="true" /> {t("New Chat")}</button>
    {#if session.chats.length}<input class="field" type="search" bind:value={words} oninput={search} placeholder={t("Search chats")} aria-label={t("Search chats")} autocomplete="off" />{/if}
    {#if session.found}
      <p class="small soft" role="status">{session.found.length ? many(session.found.length, "{count} chat found", "{count} chats found") : t("No chats found")}</p>
      <ul>
        {#each session.found as one (one.id)}
          <li><button class="pick" aria-current={one.id === session.open?.id} onclick={() => show(one.id)}>{one.name}{#if one.place}<br /><span class="small soft">{one.place}</span>{/if}</button></li>
        {/each}
      </ul>
    {:else}
      <ul>
        {#each session.chats as one (one.id)}
          <li><button class="pick" aria-current={one.id === session.open?.id} onclick={() => show(one.id)}>{one.name}</button></li>
        {/each}
      </ul>
    {/if}
    {#if session.unreadable}<p class="small soft">{many(session.unreadable, "{count} chat can't be opened, because the file is damaged or belongs to another key.", "{count} chats can't be opened, because the files are damaged or belong to another key.")}</p>{/if}
  </aside>
  <section>
    <div class="row apart top">
      {#if naming !== null}
        <form class="name" onsubmit={rename}>
          <input class="field" bind:value={naming} {@attach focus} maxlength="80" aria-label={t("Name of this chat")} autocomplete="off" onkeydown={(event) => { if (event.key === "Escape") naming = null; }} />
          <button class="button main" disabled={!naming.trim()}>{t("Save")}</button>
          <button class="button" type="button" onclick={() => (naming = null)}>{t("Cancel")}</button>
        </form>
      {:else}
        <h1>{session.secret ? t("Incognito") : session.open?.name ?? t("New Chat")}{#if session.open && !session.secret && !session.live}
          <button class="pen" aria-label={t("Rename This Chat")} title={t("Rename This Chat")} onclick={() => (naming = session.open!.name)}><Pencil size={16} aria-hidden="true" /></button>{/if}</h1>
      {/if}
      <div class="row">
        {#if ready}
          <div class="row small model"><span aria-hidden="true">{t("Model")}</span>
            <Select value={session.model} choices={session.models.map((one) => ({ value: `${one.source}/${one.name}`, name: one.title }))} choose={(next) => (session.model = next)} label={t("Model")} disabled={!!session.live} />
          </div>
          {#if session.engine !== "ollama"}<span class="small soft">{t("with {name}", { name: ENGINES[session.engine].name })}</span>{/if}
        {/if}
        {#if !session.open && ready}
          <button class="button secret" aria-pressed={session.secret} onclick={() => session.start(!session.secret)}><HatGlasses size={18} aria-hidden="true" /> {t("Incognito")}</button>
        {/if}
        {#if session.open && !session.secret && !session.live}
          {#if deleting}
            <button class="button" onclick={() => (deleting = false)}>{t("Keep")}</button>
            <button class="button risky" onclick={() => { deleting = false; void session.remove(session.open!.id); }}>{t("Delete Chat")}</button>
          {:else}
            <button class="button" onclick={() => (deleting = true)}>{t("Delete…")}</button>
          {/if}
        {/if}
      </div>
    </div>
    {#if session.secret && session.open}<p class="veil small"><HatGlasses size={18} aria-hidden="true" /> {t("This chat isn't saved. It's gone when you open another one or close AIDirectio.")}</p>{/if}
    <div class="messages" bind:this={messages} aria-live="polite" aria-busy={!!live}>
      {#each session.open?.messages ?? [] as message}{#if message.role === "user"}<p class="mine">{message.text}</p>{:else}<Answer text={message.text} />{/if}{/each}
      {#if live}
        {#if live.thinking}
          <details><summary class="soft small">{live.text ? t("What It Thought First") : t("Thinking…")}</summary><p class="soft small">{live.thinking}</p></details>
        {/if}
        {#if live.text}<Answer text={live.text} />{:else if !live.thinking}<p class="soft waking"><House size={52} awake /> <span>{say(t("Getting ready. The first answer takes longer, because the model has to be loaded."), session.engine === "koboldcpp" && t("The very first one with KoboldCpp can take a few minutes."))}</span></p>{/if}
      {/if}
      {#if session.cutOff}<p class="soft small">{t("The answer was cut off here because it got too long. Write “go on” to continue.")}</p>{/if}
      {#if session.shortened}<p class="soft small">{t("This chat is now longer than the model can keep in mind, so it no longer sees the oldest messages. For a new topic, start a new chat.")}</p>{/if}
      {#if session.loaded && !session.open && !problem && !session.outdated && ready}
        {#if session.secret}
          <div class="hello"><span class="hat"><HatGlasses size={56} aria-hidden="true" /></span><h2>{t("Just Between Us")}</h2>
            <p class="soft">{t("This chat isn't saved. It's gone when you open another one or close AIDirectio.")}</p></div>
        {:else}
          <div class="hello"><House size={136} /><h2>{t("What's on Your Mind?")}</h2>
            <p class="soft">{t("Ask anything. Your chats stay on this computer and are encrypted on its disk. A model can be wrong, so check what matters.")}</p></div>
        {/if}
      {/if}
      {#if session.outdated}
        <Update {updates} ended={() => session.load()} />
      {:else if problem}
        <Notice tone="look" title={problem[0]} text={problem[1]}>
          {#if !session.unanswered}<button class="button" onclick={() => session.load()}>{t("Try Again")}</button>{/if}
        </Notice>
      {:else if session.loaded && !ready}
        <Notice tone="look" title={t("No Model Yet")} text={t("Install a model first. Then you can chat with it here.")}><a class="button" href="#/setup/4">{t("Choose a Model")}</a></Notice>
      {/if}
      {#if session.unanswered && ready}<div><button class="button" onclick={() => session.answer()}>{t("Answer This Again")}</button></div>{/if}
    </div>
    <form class="write" onsubmit={send}>
      <textarea class="field" rows="2" bind:value={draft} onkeydown={typed} placeholder={t("Write a message")} aria-label={t("Message")}></textarea>
      {#if session.live}
        <button class="button" type="button" onclick={() => session.stop()}><Square size={16} aria-hidden="true" /> {t("Stop")}</button>
      {:else}
        <button class="button main" disabled={!draft.trim() || !ready || session.sending}><SendHorizontal size={18} aria-hidden="true" /> {t("Send")}</button>
      {/if}
      <label class="small soft"><input type="checkbox" bind:checked={session.think} /> <span>{t("Think first. Slower, but better for hard questions. Some models can't, and some always do.")}</span></label>
    </form>
  </section>
</div>

<style>
  .chat { display: grid; grid-template-columns: 16rem 1fr; height: 100%; }
  aside { display: flex; flex-direction: column; gap: 0.875rem; min-height: 0; padding: 1.25rem 1rem; border-right: 1px solid var(--line); overflow-y: auto; }
  aside > * { flex: none; }
  ul { display: grid; gap: 0.125rem; list-style: none; padding: 0; }
  .pick { width: 100%; min-height: 2.75rem; padding: 0.5rem 0.875rem; border: 0; border-radius: 0.875rem; background: none; line-height: 1.35; text-align: left; overflow-wrap: anywhere; cursor: pointer; }
  .pick:hover { background: var(--sunken); }
  .pick[aria-current="true"] { background: var(--brass-wash); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--brass) 35%, transparent); font-weight: 600; }
  section { --side: max(1.5rem, calc((100% - 48rem) / 2)); display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .top { padding: 1rem 1.5rem; }
  h1 { font-size: 1.5rem; overflow-wrap: anywhere; }
  .model { flex-wrap: nowrap; color: var(--soft); }
  .model :global(.select) { width: auto; max-width: 18rem; color: var(--ink); }
  .messages { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 1.5rem; padding: 1.25rem var(--side) 2rem; mask-image: linear-gradient(transparent, #000 1.25rem calc(100% - 2rem), transparent); }
  .messages p { white-space: pre-wrap; overflow-wrap: anywhere; }
  .mine { align-self: flex-end; max-width: 80%; padding: 0.75rem 1.25rem; border-radius: 1.375rem 1.375rem 0.375rem; background: linear-gradient(var(--act), var(--act-deep)); color: var(--on-act); }
  .hello { display: grid; justify-items: center; gap: 0.75rem; margin: auto; padding: 1rem 0; text-align: center; }
  .hello h2 { font-size: 2.125rem; } .hello p { max-width: 46ch; }
  .hat { display: grid; place-items: center; width: 8.5rem; height: 8.5rem; border-radius: 50%; background: var(--act-deep); color: var(--on-act); }
  .secret[aria-pressed="true"] { border-color: var(--brass); background: var(--brass-wash); }
  .veil { display: flex; align-items: center; gap: 0.75rem; margin: 0 var(--side); padding: 0.625rem 1.125rem; border-radius: 1rem; background: var(--act-deep); color: var(--on-act); }
  .waking { display: flex; align-items: center; gap: 0.875rem; }
  .name { display: flex; flex: 1; gap: 0.5rem; }
  .name .field { flex: 1; min-width: 8rem; }
  .pen { display: inline-grid; place-items: center; width: 2.75rem; height: 2.75rem; margin: -0.75rem 0; border: 0; border-radius: 50%; background: none; color: var(--brass); vertical-align: middle; cursor: pointer; }
  .pen:hover { background: var(--sunken); }
  .write { display: grid; grid-template-columns: 1fr auto; gap: 0.25rem 0.625rem; align-items: end; margin: 0 var(--side) 1.25rem; padding: 0.625rem; border: 1px solid var(--edge); border-radius: 1.75rem; background: var(--raised); box-shadow: var(--shadow); }
  .write:focus-within { border-color: var(--brass); box-shadow: 0 0 0 3px color-mix(in srgb, var(--brass) 18%, transparent), var(--shadow); }
  .write label { grid-column: 1 / -1; display: flex; align-items: center; gap: 0.625rem; padding: 0.375rem 0.625rem 0.125rem; line-height: 1.35; cursor: pointer; }
  textarea.field { min-height: 2.75rem; max-height: 14rem; padding: 0.625rem 0.75rem; border: 0; background: none; field-sizing: content; resize: none; outline: none; }
  @media (prefers-reduced-motion: no-preference) {
    .mine { animation: arrive 350ms var(--out); }
    .hello > :global(*) { animation: arrive 600ms var(--out) backwards; } .hello h2 { animation-delay: 80ms; } .hello p { animation-delay: 140ms; }
    .write { transition: border-color 200ms, box-shadow 250ms; }
  }
  @media (max-height: 680px) { .hello :global(.house) { display: none; } }
  @media (max-width: 900px) { .chat { grid-template-columns: 13.5rem 1fr; } }
</style>
