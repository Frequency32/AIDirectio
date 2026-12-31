import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Tone } from "./sample";

// These mirror `crates/hardware/src/lib.rs`.
export type Family = "fedora" | "debian" | "ubuntu" | "arch" | "other";
export type Driver = "ready" | "no-card" | "card-too-old" | "missing" | "restart" | "other-kernel" | "blocked"
  | "not-running" | "incomplete" | "outdated" | "silent";
export type Guide = "fedora-driver" | "fedora-secure-boot" | "debian-driver" | "debian-secure-boot" | "ubuntu-driver" | "arch-driver";
export type Report = {
  system: { name: string; family: Family; processor: string | null; threads: number; memory_mib: number | null; disk_free_mib: number | null; secure_boot: boolean };
  card: { name: string | null; memory_mib: number | null; driver_version: string | null; generation: "too-old" | "older" | "current"; asleep: boolean } | null;
  driver: Driver;
  guide: Guide | null;
};

/** In a web browser there is no computer to look at, so the setup screen shows samples instead. */
export const real = isTauri();
export const checkComputer = () => invoke<Report>("check_computer");
export const openGuide = (guide: Guide) => invoke<boolean>("open_guide", { guide });

export const gigabytes = (mib: number | null) => (mib === null ? "Unknown" : `${Math.round(mib / 1024)} GB`);

/** A step is words, or a command to type in a terminal. */
export type Step = string | { command: string };
export type Finding = { tone: Tone; title: string; text: string; steps: Step[] };

const RESTART = "Restart the computer, then check again.";

/** What a report means, in plain words, and how to fix it. */
export function explain({ system, card, driver, guide }: Report): Finding {
  const name = card?.name ?? "Your NVIDIA card";
  const look = (title: string, text: string, steps: Step[] = []): Finding => ({ tone: "look", title, text, steps });
  // Without a guide for this Linux version, say so instead of leaving the user with nothing.
  const unknown = guide ? "" : " We don't have a guide for this Linux version yet.";
  switch (driver) {
    case "ready": {
      const memory = card?.memory_mib ? ` with ${gigabytes(card.memory_mib)} of its own memory` : "";
      const nap = card?.asleep ? " It was asleep to save power, which is normal." : "";
      return { tone: "private", title: "Your Graphics Card Is Ready", text: `${name}${memory}. Its driver works (version ${card?.driver_version}).${nap}`, steps: [] };
    }
    case "no-card":
      return look("No NVIDIA Card Found", "AI will run on the processor. It works, but answers arrive slowly, so smaller models suit it best. If your laptop does have an NVIDIA card, check that it isn't switched off.");
    case "card-too-old":
      return look("Your Graphics Card Is Too Old for AI", `AI engines no longer support ${card?.name ?? "this card"}. AI will run on the processor instead, which is slower.`);
    case "missing":
      return look("Your Card Needs NVIDIA's Driver", `${name} is there, but AI can't use it without NVIDIA's own driver.${unknown}`, install(system.family, system.secure_boot, card?.generation === "current"));
    case "restart":
      return look("Restart to Finish a Driver Update", "The driver was installed or updated, but it isn't in use yet.", [RESTART]);
    case "other-kernel":
      return look("The Driver Doesn't Match the Running System", `Linux was probably updated, and the driver is ready for a different version of it.${unknown}`, [RESTART, ...(guide ? ["If this message comes back, the driver has to be installed again. The official guide explains how."] : [])]);
    case "blocked":
      return look("Secure Boot Is Probably Blocking the Driver", `The driver is installed, but your computer doesn't trust it yet. You approve it once, during a restart.${unknown}`, approve(system.family));
    case "not-running":
      return look("The Driver Is Installed but Not Running", `Often a restart is all it takes.${unknown}`, [RESTART, ...(guide ? ["If this message comes back, follow the official guide."] : [])]);
    case "incomplete":
      return look("One Part of the Driver Is Missing", `The driver runs, but the part that AI uses (called CUDA) isn't installed.${unknown}`, system.family === "fedora" ? [{ command: "sudo dnf install xorg-x11-drv-nvidia-cuda" }, "Check again."] : []);
    case "outdated":
      return look("Your Driver Is Too Old for AI", `You have version ${card?.driver_version}. AI engines need a newer one.${unknown}`, ["Install your system's updates, restart, then check again."]);
    case "silent":
      return look("Your Card Isn't Answering", `The driver runs, but ${card?.name ?? "the card"} didn't answer.${unknown}`, [RESTART]);
  }
}

// Commands appear only where the official guide gives a short, safe path for the card. Otherwise the guide itself is
// the answer. Sources: rpmfusion.org, ubuntu.com, archlinux.org/news (December 2025).
function install(family: Family, secureBoot: boolean, current: boolean): Step[] {
  if (!current) return ["Your card needs NVIDIA's older 580 driver series. The official guide explains how to get it."];
  if (family === "fedora") return [
    ...(secureBoot ? ["Your computer uses Secure Boot. Follow the guide's Secure Boot page first, or the screen may stay black."] : []),
    "Turn on the RPM Fusion software source, as the guide shows.",
    { command: "sudo dnf update" },
    "If the update installed a new kernel, restart before you go on.",
    { command: "sudo dnf install akmod-nvidia xorg-x11-drv-nvidia-cuda" },
    "Wait about 5 minutes while the driver is prepared. It's done when this shows a version number:",
    { command: "modinfo -F version nvidia" },
    RESTART,
  ];
  if (family === "ubuntu") return [{ command: "sudo apt update && sudo apt upgrade" }, { command: "sudo ubuntu-drivers install" }, RESTART];
  if (family === "arch") return [
    ...(secureBoot ? ["Your computer uses Secure Boot. Read the guide first: Arch needs extra steps for it."] : []),
    "This is for the standard Arch kernel. For any other kernel, follow the guide.",
    { command: "sudo pacman -Syu nvidia-open" },
    RESTART,
  ];
  return [];
}

function approve(family: Family): Step[] {
  if (family !== "fedora") return [];
  return [
    { command: "sudo dnf install kmodtool akmods mokutil openssl" },
    { command: "sudo kmodgenca -a" },
    "Choose a password when this asks for one. You need it once, after the restart:",
    { command: "sudo mokutil --import /etc/pki/akmods/certs/public_key.der" },
    "Restart. On the blue screen choose Enroll MOK, Continue, Yes, and type the password. The keyboard acts like an American one there.",
    "Check again.",
  ];
}
