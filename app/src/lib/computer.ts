import { num, say, t } from "./language.svelte";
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

export const gigabytes = (mib: number | null) => (mib === null ? t("Unknown") : t("{size} GB", { size: num(Math.round(mib / 1024)) }));

/** A step is words, or a command to type in a terminal. */
export type Step = string | { command: string };
export type Finding = { tone: Tone; title: string; text: string; steps: Step[] };


/** What a report means, in plain words, and how to fix it. */
export function explain({ system, card, driver, guide }: Report): Finding {
  const name = card?.name ?? t("Your NVIDIA card");
  const version = card?.driver_version ?? "?";
  const restart = t("Restart the computer, then check again.");
  const look = (title: string, text: string, steps: Step[] = []): Finding => ({ tone: "look", title, text, steps });
  // Without a guide for this Linux version, say so instead of leaving the user with nothing.
  const unknown = guide ? "" : t("We don't have a guide for this Linux version yet.");
  switch (driver) {
    case "ready": {
      const works = t("Its driver works (version {version}).", { version });
      const what = card?.memory_mib ? t("{name} with {memory} of its own memory.", { name, memory: gigabytes(card.memory_mib) }) : `${name}.`;
      return { tone: "private", title: t("Your Graphics Card Is Ready"), text: say(what, works, card?.asleep && t("It was asleep to save power, which is normal.")), steps: [] };
    }
    case "no-card":
      return look(t("No NVIDIA Card Found"), t("AI will run on the processor. It works, but answers arrive slowly, so smaller models suit it best. If your laptop does have an NVIDIA card, check that it isn't switched off."));
    case "card-too-old":
      return look(t("Your Graphics Card Is Too Old for AI"), t("AI engines no longer support {name}. AI will run on the processor instead, which is slower.", { name: card?.name ?? t("this card") }));
    case "missing":
      return look(t("Your Card Needs NVIDIA's Driver"), say(t("{name} is there, but AI can't use it without NVIDIA's own driver.", { name }), unknown), install(system.family, system.secure_boot, card?.generation === "current"));
    case "restart":
      return look(t("Restart to Finish a Driver Update"), t("The driver was installed or updated, but it isn't in use yet."), [restart]);
    case "other-kernel":
      return look(t("The Driver Doesn't Match the Running System"), say(t("Linux was probably updated, and the driver is ready for a different version of it."), unknown), [restart, ...(guide ? [t("If this message comes back, the driver has to be installed again. The official guide explains how.")] : [])]);
    case "blocked":
      return look(t("Secure Boot Is Probably Blocking the Driver"), say(t("The driver is installed, but your computer doesn't trust it yet. You approve it once, during a restart."), unknown), approve(system.family));
    case "not-running":
      return look(t("The Driver Is Installed but Not Running"), say(t("Often a restart is all it takes."), unknown), [restart, ...(guide ? [t("If this message comes back, follow the official guide.")] : [])]);
    case "incomplete":
      return look(t("One Part of the Driver Is Missing"), say(t("The driver runs, but the part that AI uses (called CUDA) isn't installed."), unknown), system.family === "fedora" ? [{ command: "sudo dnf install xorg-x11-drv-nvidia-cuda" }, t("Check again.")] : []);
    case "outdated":
      return look(t("Your Driver Is Too Old for AI"), say(t("You have version {version}. AI engines need a newer one.", { version }), unknown), [t("Install your system's updates, restart, then check again.")]);
    case "silent":
      return look(t("Your Card Isn't Answering"), say(t("The driver runs, but {name} didn't answer.", { name: card?.name ?? t("the card") }), unknown), [restart]);
  }
}

// Commands appear only where the official guide gives a short, safe path for the card. Otherwise the guide itself is
// the answer. Sources: rpmfusion.org, ubuntu.com, archlinux.org/news (December 2025).
function install(family: Family, secureBoot: boolean, current: boolean): Step[] {
  const restart = t("Restart the computer, then check again.");
  if (!current) return [t("Your card needs NVIDIA's older 580 driver series. The official guide explains how to get it.")];
  if (family === "fedora") return [
    ...(secureBoot ? [t("Your computer uses Secure Boot. Follow the guide's Secure Boot page first, or the screen may stay black.")] : []),
    t("Turn on the RPM Fusion software source, as the guide shows."),
    { command: "sudo dnf update" },
    t("If the update installed a new kernel, restart before you go on."),
    { command: "sudo dnf install akmod-nvidia xorg-x11-drv-nvidia-cuda" },
    t("Wait about 5 minutes while the driver is prepared. It's done when this shows a version number:"),
    { command: "modinfo -F version nvidia" },
    restart,
  ];
  if (family === "ubuntu") return [{ command: "sudo apt update && sudo apt upgrade" }, { command: "sudo ubuntu-drivers install" }, restart];
  if (family === "arch") return [
    ...(secureBoot ? [t("Your computer uses Secure Boot. Read the guide first: Arch needs extra steps for it.")] : []),
    t("This is for the standard Arch kernel. For any other kernel, follow the guide."),
    { command: "sudo pacman -Syu nvidia-open" },
    restart,
  ];
  return [];
}

function approve(family: Family): Step[] {
  if (family !== "fedora") return [];
  return [
    { command: "sudo dnf install kmodtool akmods mokutil openssl" },
    { command: "sudo kmodgenca -a" },
    t("Choose a password when this asks for one. You need it once, after the restart:"),
    { command: "sudo mokutil --import /etc/pki/akmods/certs/public_key.der" },
    t("Restart. On the blue screen choose Enroll MOK, Continue, Yes, and type the password. The keyboard acts like an American one there."),
    t("Check again."),
  ];
}
