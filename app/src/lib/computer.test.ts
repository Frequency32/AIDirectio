import { expect, test } from "vitest";
import { explain, type Family, type Report } from "./computer";
import { reports } from "./sample";

const commands = (report: Report) => explain(report).steps.flatMap((step) => (typeof step === "string" ? [] : [step.command]));
const missing = reports.find((one) => one.report.driver === "missing")!.report;
const on = (family: Family, secure_boot = false, generation: "older" | "current" = "current"): Report =>
  ({ ...missing, system: { ...missing.system, family, secure_boot }, card: { ...missing.card!, generation } });

test("every result has a title, a plain explanation, and green only when ready", () => {
  for (const { report } of reports) {
    const { tone, title, text } = explain(report);
    expect(tone === "private").toBe(report.driver === "ready");
    expect(`${title} ${text}`).not.toMatch(/undefined|null|NaN/);
  }
  expect(new Set(reports.map(({ report }) => report.driver)).size).toBe(11);
});

test("each distro gets its own commands", () => {
  expect(commands(on("fedora"))).toContain("sudo dnf install akmod-nvidia xorg-x11-drv-nvidia-cuda");
  expect(commands(on("ubuntu"))).toContain("sudo ubuntu-drivers install");
  expect(commands(on("arch"))).toEqual(["sudo pacman -Syu nvidia-open"]);
  expect(commands(on("debian"))).toEqual([]);
  expect(commands(on("other"))).toEqual([]);
});

test("older cards never get the commands for new ones", () => {
  for (const family of ["fedora", "ubuntu", "arch", "debian"] as const) expect(commands(on(family, false, "older"))).toEqual([]);
});

test("Secure Boot is mentioned before the driver is installed", () => {
  for (const family of ["fedora", "arch"] as const) {
    expect(explain(on(family, true)).steps[0]).toContain("Secure Boot");
    expect(explain(on(family, false)).steps[0]).not.toContain("Secure Boot");
  }
});

test("without a guide, the text says so", () => {
  expect(explain({ ...missing, guide: null }).text).toContain("don't have a guide");
});
