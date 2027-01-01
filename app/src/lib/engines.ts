import { w } from "./language.svelte";
import { Channel, invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import type { Progress } from "./ollama";

// These mirror `app/src-tauri/src/engines.rs`.
export type EngineId = "ollama" | "llama-cpp" | "koboldcpp";
export type Engine = { id: EngineId; version: string | null; outdated: boolean; running: boolean; chosen: boolean; download: number };

/** `room`: what it needs on the disk, in GB. */
export const ENGINES: Record<EngineId, { name: string; good: string; room: number }> = {
  ollama: { name: "Ollama", good: w("The easiest choice. It also looks after your models."), room: 2.8 },
  "llama-cpp": { name: "llama.cpp", good: w("Lean and fast. Ollama is built on it."), room: 1.2 },
  koboldcpp: { name: "KoboldCpp", good: w("Popular for stories and roleplay."), room: 1.2 },
};

export type Backend = {
  list(): Promise<Engine[]>;
  install(id: EngineId, tell: (progress: Progress) => void): Promise<void>;
  remove(id: EngineId): Promise<void>;
  choose(id: EngineId): Promise<void>;
  /** Opens the window with the advanced options. */
  tune(id: EngineId): Promise<void>;
};

const desktop: Backend = {
  list: () => invoke("engines"),
  install: (id, tell) => {
    const progress = new Channel<Progress>();
    progress.onmessage = tell;
    return invoke("install_engine", { id, progress });
  },
  remove: (id) => invoke("remove_engine", { id }),
  choose: (id) => invoke("choose_engine", { id }),
  tune: (id) => invoke("open_engine_options", { id }),
};

/** Made-up engines for the design preview in a web browser. */
export function sample(): Backend {
  let chosen: EngineId = "ollama";
  const versions: Record<EngineId, string | null> = { ollama: "0.40.26", "llama-cpp": "1.2.0", koboldcpp: null };
  return {
    list: async () => (Object.keys(ENGINES) as EngineId[]).map((id) => ({ id, version: versions[id], outdated: false, running: id === chosen, chosen: id === chosen, download: 7e8 })),
    install: async (id) => { versions[id] = "1.0"; },
    remove: async (id) => { versions[id] = null; if (chosen === id) chosen = "ollama"; },
    choose: async (id) => { chosen = id; },
    tune: async (id) => { open(`#/options/${id}`, "_blank", "popup,width=720,height=800"); },
  };
}

export const backend: Backend = real ? desktop : sample();
