import { expect, test, vi } from "vitest";

test("addresses open the right screen, and unknown ones open the chat", async () => {
  vi.stubGlobal("location", { hash: "" });
  vi.stubGlobal("addEventListener", () => {});
  const { parse } = await import("./nav.svelte");
  expect(parse("#/setup/3")).toEqual({ screen: "setup", step: "3" });
  expect(parse("#/away")).toEqual({ screen: "away", step: "" });
  for (const odd of ["", "#", "#/", "#/nope", "#/constructor", "javascript:alert(1)"]) expect(parse(odd).screen).toBe("chat");
});
