import { expect, test } from "vitest";
import { look, useLook } from "./look";

test("the look is remembered, and nonsense counts as the system's", () => {
  useLook("dark");
  expect([look(), document.documentElement.dataset.theme]).toEqual(["dark", "dark"]);
  useLook("");
  expect([look(), document.documentElement.dataset.theme]).toEqual(["", undefined]);
  localStorage.setItem("look", "purple");
  expect(look()).toBe("");
  localStorage.clear();
});
