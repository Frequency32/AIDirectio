import { num, t, w } from "./language.svelte";
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Progress } from "./ollama";

// These mirror `crates/models/src/lib.rs` and `app/src-tauri/src/models.rs`.
export type Fit = "card" | "shared" | "slow" | "too-big";
export type Purpose = "fastest" | "balanced" | "smartest";
export type Source = "ollama" | "hugging-face" | "file";
export type Offer = { id: string; name: string; maker: string; license: string; good_for: string; size: number; fit: Fit; suggested: Purpose | null; installed: boolean };
export type Mine = { source: Source; name: string; size: number; fit: Fit };
export type Folder = { path: string; chosen: boolean; here: boolean; free: number | null };
export type Overview = { computer: { card_mib: number | null; memory_mib: number | null }; offers: Offer[]; own: Mine[]; folder: Folder };
/** Something a search found. `listed` is its name on our own list, if it is there. */
export type Shown = { number: number; source: Source; title: string; license: string | null; size: number; fit: Fit; listed: string | null };
export type Repo = { id: string; downloads: number };
export type Tell = (progress: Progress) => void;

function told<T>(name: string, input: Record<string, unknown>, tell: Tell) {
  const progress = new Channel<Progress>();
  progress.onmessage = tell;
  return invoke<T>(name, { ...input, progress });
}

export const listModels = () => invoke<Overview>("models");
export const modelsFolder = () => invoke<Folder>("models_folder");
export const addModel = (id: string, tell: Tell) => told<void>("add_model", { id }, tell);
export const removeModel = (id: string) => invoke<void>("remove_model", { id });
export const removeOwnModel = (source: Source, name: string) => invoke<void>("remove_own_model", { source, name });
export const lookUpOllama = (name: string) => invoke<Shown[]>("look_up_ollama", { name });
export const searchHuggingFace = (words: string) => invoke<Repo[]>("search_hugging_face", { words });
export const huggingFaceVersions = (repo: string) => invoke<Shown[]>("hugging_face_versions", { repo });
export const chooseModelFile = () => invoke<Shown[]>("choose_model_file");
export const addFoundModel = (number: number, tell: Tell) => told<void>("add_found_model", { number }, tell);
export const chooseModelsFolder = (tell: Tell) => told<boolean>("choose_models_folder", {}, tell);
export const useDefaultFolder = (tell: Tell) => told<void>("use_default_folder", {}, tell);

export const gb = (bytes: number) => (bytes < 1e8 ? t("{size} MB", { size: num(Math.ceil(bytes / 1e6)) }) : t("{size} GB", { size: num(bytes / 1e9, 1) }));
export const sources: Record<Source, string> = { ollama: "Ollama", "hugging-face": "Hugging Face", file: w("a file") };
export const purposes: Record<Purpose, string> = { balanced: w("Best Balance"), fastest: w("Fastest"), smartest: w("Smartest") };
export const fits: Record<Fit, [tone: "private" | "look", text: string]> = {
  card: ["private", w("Fits your graphics card")],
  shared: ["look", w("Uses your computer's RAM, so it's slower")],
  slow: ["look", w("Slow on this computer")],
  "too-big": ["look", w("Needs more memory than you have")],
};
