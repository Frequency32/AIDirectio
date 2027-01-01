// Made-up data for the design preview. Each part is replaced by the real thing in its own build step.
import type { Chat } from "./chat.svelte";
import { w } from "./language.svelte";
import type { Report } from "./computer";

export type Tone = "private" | "look" | "exposed";

const system: Report["system"] = { name: "Fedora Linux 45", family: "fedora", processor: "Intel Core i9", threads: 32, memory_mib: 96155, disk_free_mib: 185000, secure_boot: true };
const card: Report["card"] = { name: "NVIDIA GeForce RTX 4060 Laptop GPU", memory_mib: 8188, driver_version: "620.85.02", generation: "current", asleep: false };
const stopped: Report["card"] = { ...card, memory_mib: null, driver_version: null };

/** One made-up report for each result of the computer check. The browser preview and the tests use them. */
export const reports: { name: string; report: Report }[] = [
  { name: w("Ready"), report: { system, card, driver: "ready", guide: null } },
  { name: w("No Driver"), report: { system, card: stopped, driver: "missing", guide: "fedora-driver" } },
  { name: w("Restart Needed"), report: { system, card, driver: "restart", guide: null } },
  { name: w("Secure Boot"), report: { system, card: stopped, driver: "blocked", guide: "fedora-secure-boot" } },
  { name: w("Other Kernel"), report: { system, card: stopped, driver: "other-kernel", guide: "fedora-driver" } },
  { name: w("Not Running"), report: { system, card: stopped, driver: "not-running", guide: "fedora-driver" } },
  { name: w("Part Missing"), report: { system, card: { ...card, memory_mib: null }, driver: "incomplete", guide: "fedora-driver" } },
  { name: w("Old Driver"), report: { system, card: { ...card, driver_version: "545.29.06" }, driver: "outdated", guide: "fedora-driver" } },
  { name: w("No Answer"), report: { system, card: { ...card, memory_mib: null }, driver: "silent", guide: "fedora-driver" } },
  { name: w("Old Card"), report: { system, card: { ...stopped, name: "NVIDIA GeForce GTX 680", generation: "too-old" }, driver: "card-too-old", guide: null } },
  { name: w("No NVIDIA Card"), report: { system, card: null, driver: "no-card", guide: null } },
];

export type Model = { id: string; name: string; good: string; size: number; fit: Tone; fitText: string; installed: boolean };
export const models: Model[] = [
  { id: "a", name: "Everyday 8B", good: w("Questions, writing and summaries"), size: 5.2e9, fit: "private", fitText: w("Fits your card"), installed: true },
  { id: "b", name: "Light 4B", good: w("Quick answers, uses little memory"), size: 3.3e9, fit: "private", fitText: w("Fits with room to spare"), installed: true },
  { id: "c", name: "Deep 14B", good: w("Harder questions and longer reasoning"), size: 9.3e9, fit: "look", fitText: w("Slow: too big for your card alone"), installed: false },
];


/** A made-up minute of readings around `middle`, the same every time. */
export function readings(middle: number, swing: number, seed: number): number[] {
  return Array.from({ length: 60 }, (_, i) =>
    Math.round(middle + swing * (Math.sin((i + seed) / 5) * 0.6 + Math.sin((i * seed) / 3) * 0.4)));
}

export const sampleChats: Chat[] = [
  { id: "1", name: "Dinner with What's Left", model: null, messages: [
    { role: "user", text: "I have eggs, spinach and some old bread. What can I cook?" },
    { role: "assistant", text: "A savoury bread pudding. Tear the bread into a dish, scatter the spinach over it, and pour on 4 beaten eggs mixed with a cup of milk. Bake at 180 °C until golden, about 35 minutes.\n\nAny cheese you have is good on top." },
  ] },
  { id: "2", name: "Letter to the Landlord", model: null, messages: [
    { role: "user", text: "Help me write a polite letter about the broken heater." },
    { role: "assistant", text: "Of course. When did it stop working, and have you told them before?" },
  ] },
];
