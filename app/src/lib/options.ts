import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import type { EngineId } from "./engines";

// These mirror `crates/gateway/src/options.rs`, which also has the limits.
export type Values = { range: { min: number; max: number; step: number } } | { "one-of": string[] };
export type Setting = { id: string; values: Values };
export type Chosen = Record<string, string | number>;
export type Options = { settings: Setting[]; chosen: Chosen; threads: number };

const ON_OFF = { on: "On", off: "Off" };
const tokens = (count: number) => [String(count), `${count.toLocaleString("en")} tokens`];

/** What an option is called, what it does, and the names of its choices. */
export const WORDS: Record<string, { name: string; help: string; choices?: Record<string, string> }> = {
  context: { name: "Context Length", help: "How much of a chat the model keeps in mind. 1,000 tokens are about 750 words. More needs more memory. Automatic is 8,192 tokens.",
    choices: Object.fromEntries([2048, 4096, 8192, 16384, 32768, 65536, 131072, 262144].map(tokens)) },
  "gpu-layers": { name: "Layers on the Graphics Card", help: "Automatic puts as many as fit on the card. 0 uses only the processor. 999 means all of them, and the model doesn't start if they don't fit." },
  "moe-layers": { name: "Expert Layers on the Processor", help: "Only for mixture-of-experts models. Keeps the experts of this many layers in normal memory, so that a big model runs with a small card." },
  precision: { name: "Context Precision", help: "How exactly the context is kept (KV cache). Less saves memory on the card, and answers may get slightly worse.",
    choices: { f16: "Full (f16)", q8_0: "About Half the Memory (q8_0)", q4_0: "About a Quarter (q4_0)" } },
  "flash-attention": { name: "Flash Attention", help: "A faster way to calculate that also saves memory. Turn it off only if a model writes nonsense.", choices: ON_OFF },
  threads: { name: "Processor Threads", help: "Matters when a part of the model runs on the processor. More isn't always faster." },
  batch: { name: "Batch Size", help: "How many tokens of your message are read at once. More reads long messages faster and needs more memory on the card.",
    choices: Object.fromEntries([128, 256, 512, 1024, 2048].map(tokens)) },
  mmap: { name: "Memory-Map the Model File", help: "On reads the model's file from the disk as needed. Off loads all of it into memory first.", choices: ON_OFF },
  temperature: { name: "Temperature", help: "Low is predictable and factual, high is surprising and creative. Common values are between 0.2 and 1.2." },
  "top-k": { name: "Top K", help: "Chooses each word from only this many likely ones. 0 turns it off." },
  "top-p": { name: "Top P", help: "Leaves out unlikely words beyond this share. 1 turns it off." },
  "min-p": { name: "Min P", help: "Leaves out words that are much less likely than the best one. 0 turns it off. 0.05 is a common value." },
  "repeat-penalty": { name: "Repeat Penalty", help: "Makes words that were just used less likely. 1 turns it off. More than 1.2 can harm the text." },
  dry: { name: "DRY Strength", help: "Stops whole phrases from coming back, which helps with long stories. 0 turns it off. 0.8 is a common value." },
  xtc: { name: "XTC Chance", help: "How often the most obvious words are skipped, for more creative stories. 0 turns it off. 0.5 is a common value." },
  "answer-tokens": { name: "Longest Answer", help: "In tokens, thinking included. Automatic is 8,192." },
  seed: { name: "Seed", help: "With the same number, the same question tends to get the same answer. Automatic is random." },
};

const WRITING = ["temperature", "top-k", "top-p", "min-p", "repeat-penalty", "dry", "xtc", "answer-tokens", "seed"];
export const groups = (settings: Setting[]) => [
  { title: "Memory and Speed", note: "After a change here, the model is loaded again, which takes a moment.", settings: settings.filter((one) => !WRITING.includes(one.id)) },
  { title: "How It Writes", note: "Automatic uses what the model's makers suggest, if they did.", settings: settings.filter((one) => WRITING.includes(one.id)) },
];

export type Backend = { read(): Promise<Options>; save(chosen: Chosen): Promise<void> };

// Which engine it is, the desktop program knows from the window.
const desktop: Backend = {
  read: () => invoke("engine_options"),
  save: (chosen) => invoke("save_engine_options", { chosen }),
};

/** Made-up options for the design preview in a web browser. */
export function sample(id: EngineId): Backend {
  let chosen: Chosen = {};
  const range = (id: string, min: number, max: number, step = 1): Setting => ({ id, values: { range: { min, max, step } } });
  const oneOf = (id: string): Setting => ({ id, values: { "one-of": Object.keys(WORDS[id]!.choices!) } });
  const extra = id !== "ollama";
  const settings = [
    oneOf("context"), range("gpu-layers", 0, 999), ...(extra ? [range("moe-layers", 0, 999), oneOf("precision"), oneOf("flash-attention")] : []),
    range("threads", 1, 256), oneOf("batch"), oneOf("mmap"), range("temperature", 0, 2, 0.01), range("top-k", 0, 1000), range("top-p", 0.01, 1, 0.01),
    range("min-p", 0, 1, 0.01), range("repeat-penalty", 1, 2, 0.01), ...(extra ? [range("dry", 0, 2, 0.01), range("xtc", 0, 1, 0.01)] : []),
    range("answer-tokens", 64, 32768), range("seed", 1, 2147483647),
  ];
  return { read: async () => ({ settings, chosen, threads: 16 }), save: async (one) => { chosen = one; } };
}

export const backend = (id: EngineId): Backend => (real ? desktop : sample(id));
