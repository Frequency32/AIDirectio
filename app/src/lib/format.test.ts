import { expect, test } from "vitest";
import { format } from "./format";

const plain = (text: string) => ({ kind: "text", spans: [{ kind: "text", text }] });

test("the usual signs become formatting", () => {
  expect(format("## **Birds**\n1. **Finch**: a `small` bird\n- two\n\n```js\nlet a = 1;\n**b**\n```\nEnd")).toEqual([
    { kind: "heading", spans: [{ kind: "text", text: "Birds" }] },
    { kind: "text", spans: [{ kind: "text", text: "1. " }, { kind: "bold", text: "Finch" }, { kind: "text", text: ": a " }, { kind: "code", text: "small" }, { kind: "text", text: " bird\n• two" }] },
    { kind: "code", text: "let a = 1;\n**b**" },
    plain("End"),
  ]);
});

test("everything else stays as it was written", () => {
  for (const text of ["2 ** 3 ** 4", "a * b", "#tag", "**open", "<img src=x>", "[a](https://example.com)", "![a](https://example.com/x.png)", "one\n\ntwo"]) expect(format(text)).toEqual([plain(text)]);
});

test("a half-written code block is already shown as one", () => {
  expect(format("Look:\n```\na")).toEqual([plain("Look:"), { kind: "code", text: "a" }]);
  expect(format("")).toEqual([]);
});
