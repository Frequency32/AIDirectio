import { Channel, invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import { backend as engines, ENGINES, type EngineId } from "./engines";
import { explainProblem, installOllama, ollamaOutdated, updateParts, type Progress } from "./ollama";

/** `parts` are AIDirectio's own programs and service files. */
export type Need = { what: "parts" | EngineId; download: number };
/** A new version of AIDirectio itself. Mirrors `app/src-tauri/src/news.rs`; `unknown` if nobody answered. */
export type News = { state: "off" | "by-hand" | "nothing" | "current" | "unknown" } | { state: "new"; version: string };
export type Backend = {
  needs(): Promise<Need[]>;
  run(what: Need["what"], tell: (progress: Progress) => void): Promise<void>;
  /** `now`: also if it asked less than a day ago. `wanted`: also if the daily look is switched off. */
  news?(now: boolean, wanted: boolean): Promise<News>;
  /** Installs the new version of AIDirectio, and then starts the window anew. */
  renew?(tell: (progress: Progress) => void): Promise<void>;
};

const desktop: Backend = {
  async needs() {
    const [parts, list] = await Promise.all([ollamaOutdated(), engines.list()]);
    const old = list.filter((one) => one.outdated).map((one): Need => ({ what: one.id, download: one.download }));
    // Installing an engine brings our own parts along.
    return parts && !old.length ? [{ what: "parts", download: 0 }] : old;
  },
  news: (now, wanted) => invoke("news", { now, wanted }),
  renew: async (tell) => {
    const progress = new Channel<Progress>();
    progress.onmessage = tell;
    await invoke("update_app", { progress });
    await invoke("restart_app");
  },
  run: (what, tell) => (what === "parts" ? updateParts() : what === "ollama" ? installOllama(tell) : engines.install(what, tell)),
};
const nothing: Backend = { needs: async () => [], run: async () => {} };

/** What can be updated, and the update itself. It outlives the screens, so it goes on while the user looks elsewhere. */
export class Updates {
  needs = $state.raw<Need[]>([]);
  looked = $state(false);
  working = $state.raw<{ what: Need["what"] | "app"; progress: Progress | null } | null>(null);
  news = $state.raw<News>({ state: "nothing" });
  newsProblem = $state.raw<[title: string, text: string] | undefined>();
  problem = $state.raw<[title: string, text: string] | undefined>();
  /** Grows when an update has ended, well or not. */
  ended = $state(0);
  readonly #backend: Backend;

  constructor(backend: Backend) {
    this.#backend = backend;
  }
  async look() {
    if (this.working) return;
    const needs = await this.#backend.needs();
    this.needs = needs;
    this.looked = true;
  }
  /** Whether there is a new version of AIDirectio. It really asks only once a day, unless `now`; `wanted` asks even if that is switched off. */
  async ask(now = false, wanted = false) {
    if (this.working || !this.#backend.news) return;
    this.news = await this.#backend.news(now, wanted).catch((): News => (this.news.state === "new" ? this.news : { state: "unknown" }));
  }
  /** Updates AIDirectio itself. If it works, this window is replaced by the new one. */
  async renew() {
    if (this.working || !this.#backend.renew) return;
    this.newsProblem = undefined;
    this.working = { what: "app", progress: null };
    try {
      await this.#backend.renew((progress) => { this.working = { what: "app", progress }; });
      return;
    } catch (error) {
      this.newsProblem = explainProblem(error);
    }
    this.working = null;
    await this.ask();
  }
  /** Updates everything that needs it, one after the other. */
  async start() {
    if (this.working) return;
    this.problem = undefined;
    try {
      for (const { what } of this.needs) {
        this.working = { what, progress: null };
        await this.#backend.run(what, (progress) => { if (this.working?.what === what) this.working = { what, progress }; });
      }
    } catch (error) {
      this.problem = explainProblem(error);
    }
    this.working = null;
    await this.look().catch(() => {});
    this.ended++;
  }
}
export const updates = new Updates(real ? desktop : nothing);

export const nameOf = (what: Need["what"] | "app") => (what === "parts" || what === "app" ? "AIDirectio" : ENGINES[what].name);
