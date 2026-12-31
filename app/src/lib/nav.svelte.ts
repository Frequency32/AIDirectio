export const SCREENS = ["setup", "chat", "models", "dashboard", "away", "devices", "security", "settings", "options"] as const;
export type Screen = (typeof SCREENS)[number];

/** The screen and the step in an address such as `#/setup/3`. Anything unknown opens the chat. */
export function parse(hash: string): { screen: Screen; step: string } {
  const [name = "", step = ""] = hash.replace(/^#\//, "").split("/");
  const screen = SCREENS.find((one) => one === name);
  return screen ? { screen, step } : { screen: "chat", step: "" };
}

class Nav {
  now = $state(parse(location.hash));
  constructor() {
    addEventListener("hashchange", () => (this.now = parse(location.hash)));
  }
}
export const nav = new Nav();
