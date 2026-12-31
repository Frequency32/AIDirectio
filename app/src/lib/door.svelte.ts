import { real } from "./computer";
import { backend } from "./tailscale";

/** Whether allowed devices can reach AIDirectio. The line at the top of every screen shows it. */
export const door = $state({ open: false });

export async function lookAtDoor() {
  if (real) door.open = await backend.look().then((now) => now.open, () => door.open);
}
