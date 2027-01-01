import { Channel, invoke } from "@tauri-apps/api/core";
import { real } from "./computer";
import { backend as engines, type EngineId } from "./engines";
import { t } from "./language.svelte";
import { sampleChats } from "./sample";

// These mirror `app/src-tauri/src/chat.rs` and `crates/chats/src/lib.rs`.
export type Message = { role: "user" | "assistant"; text: string };
export type ModelName = { source: string; name: string };
export type ChatModel = ModelName & { title: string };
export type Chat = { id: string; name: string; model: ModelName | null; messages: Message[] };
export type Listed = Omit<Chat, "messages">;
/** A chat with the words that were searched, and the place where they are. */
export type Found = { id: string; name: string; place: string };
export type Piece = { thinking: string } | { text: string };

export type Backend = {
  chats(): Promise<{ chats: Listed[]; unreadable: number }>;
  open(id: string): Promise<Chat>;
  models(): Promise<ChatModel[]>;
  /** The app's own parts are from an earlier version that can't chat. */
  outdated(): Promise<boolean>;
  /** The engine that will answer. */
  engine(): Promise<EngineId>;
  add(id: string | null, text: string): Promise<Chat>;
  answer(id: string, model: ModelName, think: boolean, tell: (piece: Piece) => void): Promise<{ chat: Chat; cut_off: boolean; shortened: boolean }>;
  /** Answers in a chat that is saved nowhere. */
  incognito(messages: Message[], model: ModelName, think: boolean, tell: (piece: Piece) => void): Promise<{ cut_off: boolean; shortened: boolean }>;
  stop(): Promise<void>;
  rename(id: string, name: string): Promise<void>;
  search(words: string): Promise<Found[]>;
  remove(id: string): Promise<void>;
  removeAll(): Promise<void>;
  /** Calls `changed` whenever one of the user's devices changed a chat. */
  follow(changed: () => void): void;
};

const chosenEngine = async () => (await engines.list()).find((one) => one.chosen)?.id ?? "ollama";

export const desktop: Backend = {
  chats: () => invoke("chats"),
  open: (id) => invoke("open_chat", { id }),
  models: () => invoke("chat_models"),
  outdated: () => invoke("ollama_outdated"),
  engine: chosenEngine,
  add: (id, text) => invoke("add_message", { id, text }),
  answer: (id, model, think, tell) => {
    const pieces = new Channel<Piece>();
    pieces.onmessage = tell;
    return invoke("answer", { id, source: model.source, model: model.name, think, pieces });
  },
  incognito: (messages, model, think, tell) => {
    const pieces = new Channel<Piece>();
    pieces.onmessage = tell;
    return invoke("answer_incognito", { messages, source: model.source, model: model.name, think, pieces });
  },
  stop: () => invoke("stop_answer"),
  rename: (id, name) => invoke("rename_chat", { id, name }),
  search: (words) => invoke("search_chats", { words }),
  remove: (id) => invoke("delete_chat", { id }),
  removeAll: () => invoke("delete_all_chats"),
  follow: (changed) => {
    const news = new Channel<null>();
    news.onmessage = changed;
    void invoke("follow_chats", { changed: news });
  },
};

const key = (model: ModelName) => `${model.source}/${model.name}`;

/** What the chat screen shows. It outlives the screen, so an answer goes on while the user looks at something else. */
export class Session {
  chats = $state.raw<Listed[]>([]);
  unreadable = $state(0);
  models = $state.raw<ChatModel[]>([]);
  outdated = $state(false);
  engine = $state<EngineId>("ollama");
  loaded = $state(false);
  open = $state.raw<Chat | null>(null);
  /** This chat is only here in the memory, and gone with the next one. */
  secret = $state(false);
  model = $state("");
  think = $state(false);
  /** The answer being written, and the chat it belongs to. */
  live = $state<{ id: string; thinking: string; text: string } | null>(null);
  sending = $state(false);
  cutOff = $state(false);
  /** The model no longer saw the start of this chat when it answered last. */
  shortened = $state(false);
  /** What the search found; `null` without a search. */
  found = $state.raw<Found[] | null>(null);
  #searching = 0;
  problem = $state<unknown>(null);
  readonly #backend: Backend;

  constructor(backend: Backend) {
    this.#backend = backend;
    backend.follow(() => void this.refresh());
  }

  get chosen() {
    return this.models.find((one) => key(one) === this.model);
  }
  /** The last message has no answer, because something went wrong or it was stopped early. */
  get unanswered() {
    return !this.live && !this.sending && this.open?.messages.at(-1)?.role === "user";
  }

  async load() {
    this.problem = null;
    try {
      await this.#list();
      this.outdated = await this.#backend.outdated();
      this.engine = await this.#backend.engine();
      if (!this.outdated) this.models = await this.#backend.models();
      if (!this.chosen) this.#suit(this.open ?? this.chats[0]);
    } catch (problem) {
      this.problem = problem;
    }
    this.loaded = true;
  }
  async #list() {
    ({ chats: this.chats, unreadable: this.unreadable } = await this.#backend.chats());
  }
  /** A device changed something. What is being written here goes on. */
  async refresh() {
    try {
      await this.#list();
      const open = this.open;
      if (!open || this.secret || this.live || this.sending) return;
      const now = this.chats.some((one) => one.id === open.id) ? await this.#backend.open(open.id) : null;
      if (this.open !== open || this.live || this.sending) return;
      if (now) this.open = now;
      else this.start();
    } catch {
      // The next look at the chats says what is wrong.
    }
  }
  /** Goes on with the model that answered last. */
  #suit(chat: Listed | undefined) {
    const last = this.models.find((one) => chat?.model && key(one) === key(chat.model)) ?? this.chosen ?? this.models[0];
    this.model = last ? key(last) : "";
  }

  start(secret = false) {
    // Nobody will ever see the rest of this answer.
    if (this.secret && this.live) this.stop();
    this.open = null;
    this.secret = secret;
    this.problem = null;
    this.cutOff = false;
    this.shortened = false;
  }
  async show(id: string) {
    this.start();
    try {
      this.open = await this.#backend.open(id);
      this.#suit(this.open);
    } catch (problem) {
      this.problem = problem;
    }
  }
  /** Returns false if the message wasn't saved, so that the user can keep it. */
  async send(text: string): Promise<boolean> {
    if (this.live || this.sending || !this.chosen) return false;
    if (this.secret) {
      this.open = { id: "", name: "", model: null, messages: [...(this.open?.messages ?? []), { role: "user", text }] };
      void this.answer();
      return true;
    }
    this.sending = true;
    this.problem = null;
    try {
      this.open = await this.#backend.add(this.open?.id ?? null, text);
      await this.#list();
    } catch (problem) {
      this.problem = problem;
      return false;
    } finally {
      this.sending = false;
    }
    void this.answer();
    return true;
  }
  async answer() {
    const [chat, model] = [this.open, this.chosen];
    if (!chat || !model || this.live) return;
    this.problem = null;
    this.cutOff = false;
    this.shortened = false;
    this.live = { id: chat.id, thinking: "", text: "" };
    const here = () => this.open?.id === chat.id;
    const how = { source: model.source, name: model.name };
    const tell = (piece: Piece) => {
      if (!this.live) return;
      if ("text" in piece) this.live.text += piece.text;
      else if ("thinking" in piece) this.live.thinking += piece.thinking;
    };
    if (this.secret) {
      try {
        const result = await this.#backend.incognito(chat.messages, how, this.think, tell);
        if (here()) [this.cutOff, this.shortened] = [result.cut_off, result.shortened];
      } catch (problem) {
        if (here()) this.problem = problem;
      }
      const text = this.live.text;
      if (here() && text.trim()) this.open = { ...chat, messages: [...chat.messages, { role: "assistant", text }] };
      this.live = null;
      return;
    }
    try {
      const result = await this.#backend.answer(chat.id, how, this.think, tell);
      if (here()) [this.open, this.cutOff, this.shortened] = [result.chat, result.cut_off, result.shortened];
    } catch (problem) {
      // What was already written has been saved.
      if (here()) {
        this.open = await this.#backend.open(chat.id).catch(() => this.open);
        this.problem = problem;
      }
    }
    this.live = null;
    await this.#list().catch(() => {});
  }
  stop() {
    void this.#backend.stop();
  }
  async rename(id: string, name: string) {
    this.problem = null;
    try {
      await this.#backend.rename(id, name);
      if (this.open?.id === id) this.open = await this.#backend.open(id);
      await this.#list();
    } catch (problem) {
      this.problem = problem;
    }
  }
  async search(words: string) {
    const mine = ++this.#searching;
    let found: Found[] | null = null;
    if (words.trim()) {
      try {
        found = await this.#backend.search(words);
      } catch (problem) {
        this.problem = problem;
      }
    }
    // An older search may end later than a newer one.
    if (mine === this.#searching) this.found = found;
  }
  async remove(id: string) {
    this.problem = null;
    try {
      await this.#backend.remove(id);
      if (this.open?.id === id) this.start();
      this.found = this.found?.filter((one) => one.id !== id) ?? null;
      await this.#list();
    } catch (problem) {
      this.problem = problem;
    }
  }
  /** Throws if it didn't work. */
  async removeAll() {
    await this.#backend.removeAll();
    this.start();
    this.chats = [];
    this.found = null;
    this.unreadable = 0;
  }
}

/** A made-up backend for the design preview in a web browser. */
export function sample(): Backend {
  let all: Chat[] = structuredClone(sampleChats);
  const find = (id: string) => structuredClone(all.find((one) => one.id === id)!);
  const push = (id: string, message: Message) => { all.find((one) => one.id === id)!.messages.push(message); };
  return {
    chats: async () => ({ chats: all, unreadable: 0 }),
    open: async (id) => find(id),
    models: async () => [{ source: "list", name: "a", title: "Everyday 8B" }, { source: "list", name: "b", title: "Light 4B" }],
    outdated: async () => false,
    engine: chosenEngine,
    add: async (id, text) => {
      id ??= String(all.length + 1);
      if (!all.some((one) => one.id === id)) all = [{ id, name: text.slice(0, 40), model: null, messages: [] }, ...all];
      push(id, { role: "user", text });
      return find(id);
    },
    answer: async (id) => {
      push(id, { role: "assistant", text: t("This is only a design preview, so no AI is answering. Chatting works in the desktop app.") });
      return { chat: find(id), cut_off: false, shortened: false };
    },
    incognito: async (_messages, _model, _think, tell) => {
      tell({ text: t("This is only a design preview, so no AI is answering. Chatting works in the desktop app.") });
      return { cut_off: false, shortened: false };
    },
    rename: async (id, name) => { all = all.map((one) => (one.id === id ? { ...one, name } : one)); },
    search: async (words) => all.filter((one) => JSON.stringify(one).toLowerCase().includes(words.trim().toLowerCase())).map(({ id, name }) => ({ id, name, place: "" })),
    stop: async () => {},
    remove: async (id) => { all = all.filter((one) => one.id !== id); },
    removeAll: async () => { all = []; },
    follow: () => {},
  };
}

export const session = new Session(real ? desktop : sample());
