import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Session, type Backend, type Chat as Kept, type Piece } from "../lib/chat.svelte";
import { Updates } from "../lib/updates.svelte";
import Chat from "./Chat.svelte";

let kept: Kept[];
/** The last thing that was asked incognito. */
let asked: unknown;
let backend: Backend;
let session: Session;
/** A device changed something. */
let changed: () => void;
let page: Record<string, unknown>;
/** The answer being written: tell pieces, then finish or fail. */
let writing: { think: boolean; model: string; tell(piece: Piece): void; finish(text: string, cut_off?: boolean, shortened?: boolean): void; fail(problem: string): void } | undefined;

const text = () => document.body.textContent ?? "";
const settle = async () => { for (let i = 0; i < 4; i++) { await new Promise((done) => setTimeout(done)); flushSync(); } };
const button = (name: string) => [...document.querySelectorAll("button")].find((one) => one.textContent?.trim() === name);
const click = async (name: string) => { button(name)!.click(); await settle(); };
const bubbles = () => [...document.querySelectorAll(".messages > .mine, .messages > .answer")].map((one) => one.textContent);
const type = async (words: string) => {
  const field = document.querySelector("textarea")!;
  field.value = words;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  await settle();
};
const show = async () => { session = new Session(backend); page = mount(Chat, { target: document.body, props: { session } }); await settle(); };
const find = (id: string) => structuredClone(kept.find((one) => one.id === id)!);

beforeEach(() => {
  writing = undefined;
  kept = [{ id: "old", name: "Old Chat", model: { source: "file", name: "mine" }, messages: [{ role: "user", text: "hi" }, { role: "assistant", text: "Hello!" }] }];
  backend = {
    chats: async () => ({ chats: structuredClone(kept), unreadable: 0 }),
    open: async (id) => find(id),
    models: async () => [{ source: "list", name: "small", title: "Small One" }, { source: "file", name: "mine", title: "mine" }],
    outdated: async () => false,
    engine: async () => "ollama",
    add: async (id, words) => {
      if (!id) kept.unshift({ id: (id = "new"), name: words, model: null, messages: [] });
      kept.find((one) => one.id === id)!.messages.push({ role: "user", text: words });
      return find(id);
    },
    answer: (id, model, think, tell) => new Promise((done, failed) => {
      writing = {
        think, model: `${model.source}/${model.name}`, tell,
        finish: (words, cut_off = false, shortened = false) => { kept.find((one) => one.id === id)!.messages.push({ role: "assistant", text: words }); done({ chat: find(id), cut_off, shortened }); },
        fail: failed,
      };
    }),
    incognito: (messages, model, think, tell) => new Promise((done, failed) => {
      asked = messages;
      writing = { think, model: `${model.source}/${model.name}`, tell, finish: (_, cut_off = false, shortened = false) => done({ cut_off, shortened }), fail: failed };
    }),
    stop: vi.fn(async () => {}),
    rename: async (id, name) => { kept.find((one) => one.id === id)!.name = name; },
    search: async (words) => kept.filter((one) => JSON.stringify(one).includes(words)).map(({ id, name }) => ({ id, name, place: `…${words}…` })),
    remove: async (id) => { kept = kept.filter((one) => one.id !== id); },
    removeAll: async () => { kept = []; },
    follow: (tell) => { changed = tell; },
  };
});
afterEach(() => unmount(page));

test("an incognito chat is never given to the store, and is gone with the next chat", async () => {
  const add = vi.spyOn(backend, "add");
  const answer = vi.spyOn(backend, "answer");
  await show();
  await click("Incognito");
  expect(text()).toContain("Just Between Us");
  await type("secret one");
  writing!.tell({ text: "I see." });
  writing!.finish("");
  await settle();
  expect(bubbles()).toEqual(["secret one", "I see."]);
  await type("secret two");
  expect(asked).toEqual([{ role: "user", text: "secret one" }, { role: "assistant", text: "I see." }, { role: "user", text: "secret two" }]);
  // A device changes something meanwhile, and the answer breaks off: what is there stays.
  changed();
  writing!.tell({ text: "Half" });
  writing!.fail("answer-broke");
  await settle();
  expect(bubbles()).toEqual(["secret one", "I see.", "secret two", "Half"]);
  expect(button("Delete…")).toBeUndefined();
  await type("third");
  await click("New Chat");
  expect(backend.stop).toHaveBeenCalled();
  writing!.finish("");
  await settle();
  expect(text()).not.toContain("secret");
  expect(text()).toContain("What's on Your Mind?");
  expect([add.mock.calls.length, answer.mock.calls.length, kept.length]).toEqual([0, 0, 1]);
  // The next one is saved as always.
  await type("open");
  expect(add).toHaveBeenCalledOnce();
});

test("a question is answered bit by bit, as text and never as HTML", async () => {
  await show();
  await type("<img src=x>");
  expect(document.querySelector("textarea")!.value).toBe("");
  // It went on with the model of the newest chat.
  expect(writing).toMatchObject({ model: "file/mine", think: false });
  writing!.tell({ thinking: "Hm" });
  await settle();
  expect(text()).toContain("Thinking…");
  writing!.tell({ text: "<b>He" });
  writing!.tell({ text: "llo</b>" });
  await settle();
  expect(bubbles()).toEqual(["<img src=x>", "<b>Hello</b>"]);
  writing!.finish("<b>Hello</b>", true);
  await settle();
  expect(bubbles()).toEqual(["<img src=x>", "<b>Hello</b>"]);
  expect(document.querySelector(".messages img, .messages b, .messages a")).toBeNull();
  expect(text()).toContain("cut off");
  expect(button("Stop")).toBeUndefined();
});

test("nothing is sent twice while an answer is written, and it can be stopped", async () => {
  await show();
  await type("one");
  await type("two");
  expect(kept[0]!.messages).toHaveLength(1);
  expect(document.querySelector("textarea")!.value).toBe("two");
  await click("Stop");
  expect(backend.stop).toHaveBeenCalledOnce();
});

test("an answer goes on in its own chat while another one is shown", async () => {
  await show();
  await type("question");
  writing!.tell({ text: "Half" });
  await click("Old Chat");
  expect(bubbles()).toEqual(["hi", "Hello!"]);
  writing!.finish("Half and half");
  await settle();
  expect(bubbles()).toEqual(["hi", "Hello!"]);
  await click("question");
  expect(bubbles()).toEqual(["question", "Half and half"]);
});

test("after a failure the question is kept and can be answered again", async () => {
  await show();
  await type("question");
  writing!.fail("model-not-starting");
  await settle();
  expect(text()).toContain("The Model Didn't Start");
  expect(bubbles()).toEqual(["question"]);
  await click("Answer This Again");
  expect(text()).not.toContain("The Model Didn't Start");
  writing!.finish("Now it works");
  await settle();
  expect(bubbles()).toEqual(["question", "Now it works"]);
});

test("a message that couldn't be saved stays in the field", async () => {
  await show();
  backend.add = async () => { throw "password-store-locked"; };
  await type("precious words");
  expect(document.querySelector("textarea")!.value).toBe("precious words");
  expect(text()).toContain("Your Password Store Is Locked");
  expect(writing).toBeUndefined();
});

test("says when the model no longer sees the start of a chat", async () => {
  await show();
  await type("question");
  writing!.finish("answer", false, true);
  await settle();
  expect(text()).toContain("no longer sees the oldest messages");
  await click("Old Chat");
  expect(text()).not.toContain("no longer sees the oldest messages");
});

test("a chat can be renamed", async () => {
  await show();
  await click("Old Chat");
  document.querySelector<HTMLButtonElement>('[aria-label="Rename This Chat"]')!.click();
  await settle();
  const field = document.querySelector<HTMLInputElement>('[aria-label="Name of this chat"]')!;
  expect(field.value).toBe("Old Chat");
  field.value = "Garden";
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  await settle();
  expect(document.querySelector("h1")!.textContent!.trim()).toBe("Garden");
  expect(button("Garden")).toBeDefined();
});

test("searching shows the chats with these words, and an empty search all of them", async () => {
  kept.push({ id: "second", name: "Second", model: null, messages: [{ role: "user", text: "tulips" }] });
  await show();
  const field = document.querySelector<HTMLInputElement>('[type="search"]')!;
  const search = async (words: string) => {
    field.value = words;
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await new Promise((done) => setTimeout(done, 230));
    await settle();
    return [...document.querySelectorAll(".pick")].map((one) => one.textContent);
  };
  expect(await search("tulips")).toEqual(["Second…tulips…"]);
  expect(await search("nothing like it")).toEqual([]);
  expect(text()).toContain("No chats found");
  expect(await search("")).toEqual(["Old Chat", "Second"]);
});

test("deleting a chat asks first", async () => {
  await show();
  await click("Old Chat");
  await click("Delete…");
  expect(kept).toHaveLength(1);
  await click("Delete Chat");
  expect(kept).toHaveLength(0);
  expect(document.querySelector("h1")!.textContent).toBe("New Chat");
});

test("says what is missing: a model, or the update", async () => {
  backend.models = async () => [];
  await show();
  expect(text()).toContain("No Model Yet");
  unmount(page);
  let old = true;
  backend.outdated = async () => old;
  const updates = new Updates({ needs: async () => (old ? [{ what: "parts", download: 0 }] : []), run: async () => { old = false; } });
  session = new Session(backend);
  page = mount(Chat, { target: document.body, props: { session, updates } });
  await settle();
  expect(text()).toContain("An Update Is Ready");
  await type("hello");
  expect(kept).toHaveLength(1);
  // Right here, without going to another screen.
  await click("Update");
  expect(location.hash).toBe("");
  expect(text()).not.toContain("An Update Is Ready");
  expect(session.outdated).toBe(false);
});

test("what the phone changes shows up here, and never disturbs an answer", async () => {
  await show();
  await click("Old Chat");
  kept[0]!.messages.push({ role: "user", text: "from the phone" });
  changed();
  await settle();
  expect(bubbles()).toContain("from the phone");
  await type("mine");
  writing!.tell({ text: "Half" });
  kept[0]!.name = "Renamed There";
  changed();
  await settle();
  expect(text()).toContain("Renamed There");
  expect(text()).toContain("Half");
  writing!.finish("Half an answer");
  await settle();
  kept = [];
  changed();
  await settle();
  expect(document.querySelector("h1")!.textContent).toBe("New Chat");
});
