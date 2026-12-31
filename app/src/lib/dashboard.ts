import { invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import { ENGINES, type EngineId } from "./engines";
import { readings, type Tone } from "./sample";

// These mirror `app/src-tauri/src/dashboard.rs` and `crates/hardware/src/live.rs`.
export type CardNow = { asleep: boolean; name: string | null; percent: number | null; used_mib: number | null; memory_mib: number | null; celsius: number | null; watts: number | null };
export type InMemory = { engine: EngineId; source: string; name: string; title: string; size: number; on_card: number; context: number };
export type Now = {
  readings: { processor_percent: number | null; memory_used_mib: number | null; memory_mib: number | null; card: CardNow | null };
  engine: "missing" | "outdated" | "running" | "resting" | "failed" | "silent";
  /** The one that answers the next question. */
  chosen: EngineId;
  loaded: InMemory[];
  answering: boolean;
  speed: { title: string; tokens_per_second: number } | null;
  drive: { free: number; total: number } | null;
};

/** Seconds between two looks. */
export const EVERY = 2;
/** One minute. */
export const KEEP = 60 / EVERY + 1;

export type Finding = { tone: Tone; title: string; text: string; link?: [name: string, address: string] };

/** The most important thing to know right now, in plain words. */
export function sum({ readings: { card, memory_used_mib: used, memory_mib: memory }, engine, loaded, answering, drive, chosen }: Now): Finding {
  const look = (title: string, text: string, link?: Finding["link"]): Finding => ({ tone: "look", title, text, link });
  const model = loaded[0];
  const name = ENGINES[model?.engine ?? chosen].name;
  if (engine === "missing") return look("Ollama Isn't Installed", "It's the program that runs your AI.", ["Install Ollama", "#/setup/3"]);
  // The dashboard shows the update itself here.
  if (engine === "outdated") return look("A Small Update Is Needed", "The parts that run Ollama are from an earlier version of AIDirectio.");
  if (!drive) return look("The Folder for Models Is Missing", "The drive with your models doesn't seem to be connected. Connect it, or change the folder.", ["Go to Engines and Models", "#/models"]);
  if (engine === "failed") return look("Ollama Couldn't Start", "It tries again with your next question. If this message stays, restart the computer.");
  if (engine === "silent") return look("Ollama Doesn't Answer", "It may be busy loading a big model. If this message stays, restart the computer.");
  if (card?.celsius && card.celsius >= 88) return look("Your Graphics Card Is Very Hot", "It slows down by itself to protect itself. Check that nothing covers the fans and that air can get out.");
  if (used && memory && used / memory > 0.95) return look("The Memory Is Almost Full", "Everything may become slow. Close other big programs, or free the memory a model uses.");
  if (drive.free < 5e9) return look("The Drive with Your Models Is Almost Full", "Delete a model you don't need, or choose another folder.", ["Go to Engines and Models", "#/models"]);
  if (model && card && !card.asleep && model.on_card === 0) return look(`${model.title} Doesn't Use Your Graphics Card`, "Other programs may fill its memory. Close them, free the model's memory below, and ask again.");
  if (engine === "resting" && !model) return { tone: "private", title: "Everything Is Fine", text: `${name} is resting. It starts by itself with your next question.` };
  return { tone: "private", title: "Everything Is Running Well", text: answering ? `${name} is writing an answer.` : model ? `${model.title} is ready to answer at once.` : `${name} is ready. The model loads with your next question.` };
}

/** Where a loaded model is, in plain words. */
export function place({ size, on_card }: InMemory): string {
  if (!on_card) return "All of it is in the computer's memory";
  if (on_card >= size) return "All of it is on the graphics card";
  return `${Math.max(1, Math.min(99, Math.round((on_card / size) * 100)))}% is on the graphics card, the rest in the computer's memory`;
}

/** Made-up numbers for the design preview in a web browser. */
function sample(): () => Promise<Now> {
  let at = 0;
  const [percent, used, celsius, watts, processor, memory] = [readings(78, 16, 7), readings(6100, 300, 2), readings(66, 4, 5), readings(82, 14, 3), readings(18, 9, 6), readings(21000, 900, 8)];
  return async () => {
    const now = at++ % 60;
    return {
      readings: { processor_percent: processor![now]!, memory_used_mib: memory![now]!, memory_mib: 96155, card: { asleep: false, name: "NVIDIA GeForce RTX 4060 Laptop GPU", percent: percent![now]!, used_mib: used![now]!, memory_mib: 8188, celsius: celsius![now]!, watts: watts![now]! } },
      engine: "running", chosen: "ollama", answering: true, speed: { title: "Everyday 8B", tokens_per_second: 41 }, drive: { free: 181e9, total: 500e9 },
      loaded: [{ engine: "ollama", source: "list", name: "a", title: "Everyday 8B", size: 6e9, on_card: 6e9, context: 8192 }],
    };
  };
}

export type Backend = { look(): Promise<Now>; unload(): Promise<void> };
export const backend: Backend = real
  ? { look: () => invoke("dashboard"), unload: () => invoke("unload_models") }
  : { look: sample(), unload: async () => {} };
