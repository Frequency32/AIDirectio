<script lang="ts">
  import { t, w } from "./lib/language.svelte";
  import Gauge from "@lucide/svelte/icons/gauge";
  import Globe from "@lucide/svelte/icons/globe-lock";
  import MessageCircle from "@lucide/svelte/icons/message-circle";
  import MonitorSmartphone from "@lucide/svelte/icons/monitor-smartphone";
  import Package from "@lucide/svelte/icons/package";
  import Cog from "@lucide/svelte/icons/settings";
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import WandSparkles from "@lucide/svelte/icons/wand-sparkles";
  import { innerWidth } from "svelte/reactivity/window";
  import { real } from "./lib/computer";
  import { door, lookAtDoor } from "./lib/door.svelte";
  import { nav, type Screen } from "./lib/nav.svelte";
  import House from "./lib/House.svelte";
  import NewVersion from "./lib/NewVersion.svelte";
  import ReachLine from "./lib/ReachLine.svelte";
  import Away from "./screens/Away.svelte";
  import Chat from "./screens/Chat.svelte";
  import Dashboard from "./screens/Dashboard.svelte";
  import Devices from "./screens/Devices.svelte";
  import Models from "./screens/Models.svelte";
  import Options from "./screens/Options.svelte";
  import Security from "./screens/Security.svelte";
  import Settings from "./screens/Settings.svelte";
  import Setup from "./screens/Setup.svelte";

  const menu: { id: Screen; name: string; icon: typeof Globe }[] = [
    { id: "chat", name: w("Chat"), icon: MessageCircle },
    { id: "models", name: w("Engines and Models"), icon: Package },
    { id: "dashboard", name: w("Dashboard"), icon: Gauge },
    { id: "away", name: w("Away from Home"), icon: Globe },
    { id: "devices", name: w("Devices"), icon: MonitorSmartphone },
    { id: "security", name: w("Security Check"), icon: ShieldCheck },
    { id: "settings", name: w("Settings"), icon: Cog },
  ];
  const screens = { setup: Setup, chat: Chat, models: Models, dashboard: Dashboard, away: Away, devices: Devices, security: Security, settings: Settings, options: Options };
  // It changes from another screen, or when Tailscale is switched off elsewhere.
  $effect(() => {
    void nav.now.screen;
    void lookAtDoor();
  });
  const alone = $derived(nav.now.screen === "setup" || nav.now.screen === "options");
  const Current = $derived(screens[nav.now.screen]);
</script>

{#if nav.now.screen !== "options"}
<p class="preview">
  {#if real}
    <span><strong>{t("Early version.")}</strong> {t("Nobody from outside has reviewed its security yet.")}</span>
  {:else}
    <span><strong>{t("Design preview.")}</strong> {t("Everything here is sample data. Nothing is installed or changed.")}</span>
  {/if}
  {#if alone}<a href="#/chat">{t("Main App")}</a>{:else}<a href="#/setup/1"><WandSparkles size={14} aria-hidden="true" /> {t("First-Time Setup")}</a>{/if}
</p>
{/if}

{#if alone}
  <main class="alone"><Current /></main>
{:else}
  <div class="shell">
    <nav aria-label={t("Main")}>
      <strong class="brand"><House size={38} plain /> <span>AIDirectio</span></strong>
      {#each menu as item}
        <a href="#/{item.id}" title={(innerWidth.current ?? 0) <= 1080 ? t(item.name) : undefined} aria-current={nav.now.screen === item.id ? "page" : undefined}>
          <item.icon size={20} strokeWidth={1.75} aria-hidden="true" /> <span>{t(item.name)}</span>
        </a>
      {/each}
    </nav>
    <div class="side">
      <header><ReachLine now={real} open={door.open} /></header>
      <NewVersion />
      <main class={{ full: nav.now.screen === "chat" }}><Current /></main>
    </div>
  </div>
{/if}

<style>
  :global(body) { display: flex; flex-direction: column; height: 100dvh; }
  .preview { display: flex; flex-wrap: wrap; justify-content: center; gap: 0.125rem 1.25rem; max-width: none; padding: 0.3125rem 1rem; background: #06130f; color: var(--lacquer-soft); font-size: 0.8125rem; }
  .preview a { display: inline-flex; align-items: center; gap: 0.375rem; color: var(--lacquer-brass); text-underline-offset: 3px; }
  .shell { flex: 1; display: grid; grid-template-columns: 16rem 1fr; min-height: 0; }
  nav { display: flex; flex-direction: column; gap: 0.25rem; padding: 1.25rem 0.875rem; background: var(--lacquer); color: var(--on-lacquer); overflow-y: auto; box-shadow: inset -1px 0 #dfc48b2e; }
  nav :focus-visible, .preview :focus-visible { outline-color: var(--lacquer-brass); outline-offset: 0; }
  .brand { display: flex; align-items: center; gap: 0.75rem; padding: 0 0.625rem 1.5rem; font: 400 1.4375rem/1 var(--title); letter-spacing: 0.01em; }
  nav a { position: relative; display: flex; flex: none; align-items: center; gap: 0.875rem; min-height: 2.875rem; padding: 0 0.875rem; border-radius: 0.875rem; color: var(--lacquer-soft); text-decoration: none; font-weight: 500; }
  nav a:hover { background: #ffffff0d; color: var(--on-lacquer); }
  nav a[aria-current] { background: linear-gradient(90deg, #dfc48b2e, #dfc48b0f); color: #fff; box-shadow: inset 0 0 0 1px #dfc48b38; }
  nav a[aria-current] :global(svg) { color: var(--lacquer-brass); }
  .side { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: radial-gradient(48rem 24rem at 100% 0, color-mix(in srgb, var(--brass) 9%, transparent), transparent); }
  header { padding: 0.8125rem 2rem; border-bottom: 1px solid var(--line); }
  main { flex: 1; min-height: 0; overflow-y: auto; padding: 2rem; }
  main.full { padding: 0; }
  .alone { padding: 2.5rem 1.5rem; background: radial-gradient(60rem 30rem at 50% -6rem, color-mix(in srgb, var(--brass) 14%, transparent), transparent); }
  @media (prefers-reduced-motion: no-preference) { nav a { transition: background-color 200ms, color 200ms; } }
  @media (max-width: 1080px) {
    .shell { grid-template-columns: 4.75rem 1fr; }
    nav a { justify-content: center; padding: 0; }
    .brand { justify-content: center; padding: 0 0 1.25rem; }
    nav span { position: absolute; clip-path: inset(50%); width: 1px; height: 1px; overflow: hidden; }
    header { padding-inline: 1.25rem; } main { padding: 1.5rem 1.25rem; }
  }
</style>
