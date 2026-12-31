// Light, dark or as the system has it. Remembered on this computer; it says nothing about the user.
export type Look = "" | "light" | "dark";
const valid = (value: unknown): value is Look => value === "light" || value === "dark";

export function look(): Look {
  try {
    const kept = localStorage.getItem("look");
    return valid(kept) ? kept : "";
  } catch {
    return "";
  }
}
export function useLook(next: Look = look()) {
  if (next) document.documentElement.dataset.theme = next;
  else delete document.documentElement.dataset.theme;
  try {
    if (next) localStorage.setItem("look", next);
    else localStorage.removeItem("look");
  } catch { /* Then it lasts until the window is closed. */ }
}
