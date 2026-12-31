// The page for the user's other devices, which can also be installed as an app. The gateway hands it out just as it is
// here: no build step, nothing from elsewhere. Chats are only in memory here; saved ones stay on the computer at home.
import { ask, forget, installed, listen, load, pair, Problem, send, word } from "./home.js";
import { byHand, findCode, goOnHere } from "./pair.js";
import { button, house, main, make, message, round, sheet, show, sign } from "./parts.js";

const WORDS = {
  "code-over": ["This Code No Longer Works", "On your computer, choose Add a Device again and use the new code."],
  "code-used": ["Another Device Used This Code", "If that wasn't you, refuse it on your computer. Then make a new code."],
  refused: ["Your Computer Said No", "This device wasn't added."],
  "not-paired": ["This Device Isn't Added", "It was removed, or this browser forgot it. You can add it again."],
  "chat-busy": ["Your AI Is Busy", "It's answering someone else. Try again in a moment."],
  "message-too-long": ["That's Too Long", "Send a shorter message or start a new chat."],
  "answer-broke": ["The Answer Broke Off", "Try again."],
  "engine-away": ["Your AI Isn't Answering", "Check on your computer whether it's running."],
  "model-not-starting": ["The Model Didn't Start", "Choose another model, or try again."],
  "chat-gone": ["This Chat Is Gone", "It was deleted on your computer. Start a new chat."],
  "chat-unreadable": ["This Chat Can't Be Opened", "Its file on your computer is damaged or was changed."],
  "chat-disk": ["Your Computer Couldn't Save That", "Its drive may be full."],
  "no-model": ["No Model Yet", "Add a model on your computer first."],
  away: ["Your Home Computer Isn't Answering", "Check that Tailscale is connected on this device, that your computer is switched on, and that AIDirectio is running there."],
  old: ["This Browser Is Too Old", "Update it, then open this page again."],
  failed: ["That Didn't Work", "Try again."],
};
const words = (error) => WORDS[word(error)] ?? WORDS.failed;
/** With these, a device can still chat. */
const NOT_SAVED = {
  "chats-not-allowed": "Chats aren't being saved. To change that, open Devices on your computer and allow this device to see saved chats.",
  "chats-away": "Chats aren't being saved, because AIDirectio isn't open on your computer.",
};
for (const one of ["no-password-store", "password-store-locked", "chat-key-missing", "failed"]) NOT_SAVED[one] = "Chats aren't being saved, because your computer can't open them right now. Look at AIDirectio there.";

/** Understands blocks between ``` and **bold**. */
export function format(answer) {
  const parts = answer.split(/^\s*```.*$/m);
  return parts.flatMap((part, number) => {
    const text = part.replace(/^\n+|\s+$/g, "");
    if (!text) return [];
    if (number % 2) return [make("pre", { tabIndex: 0 }, make("code", {}, text))];
    const line = text.replace(/^#{1,6} +(.+)$/gm, (_, title) => `**${title.replaceAll("**", "")}**`).replace(/^(\s*)[-*] +(?=\S)/gm, "$1• ");
    return [make("p", {}, ...line.split(/\*\*(?=\S)([^\n]*?\S)\*\*/g).map((one, place) => (place % 2 ? make("strong", {}, one) : one)))];
  });
}

// ---- Installing.

/** The browser's own offer to install this page, if it has made one. */
let offer;
let offered = () => {};
addEventListener("beforeinstallprompt", (event) => { event.preventDefault(); offer = event; offered(); });
addEventListener("appinstalled", () => { offer = undefined; offered(); });

async function install() {
  if (!offer) return sheet("Install the App", (close) => [byHand(), make("p", { className: "soft" }, "The app has its own keys, so add it as a new device once it's open. You can then remove this browser under Devices on your computer."), main("Done", close)]);
  const asked = offer;
  // It can be used only once.
  offer = undefined;
  await asked.prompt();
  offered();
}

// ---- The offline shell, and new versions of this page.

/** Whether starting anew would lose nothing. */
let idle = () => false;
let outdated = false;
const renew = () => { if (outdated && idle()) location.reload(); };

function keepShell() {
  const worker = navigator.serviceWorker;
  if (!worker) return;
  // The browser takes a program to run beside the page only from here, and only this one.
  const rule = globalThis.trustedTypes?.createPolicy("aidirectio", { createScriptURL: (path) => { if (path !== "/worker.js") throw new TypeError(path); return path; } });
  const before = worker.controller;
  worker.addEventListener("controllerchange", () => { outdated = Boolean(before); renew(); });
  const ready = worker.register(rule ? rule.createScriptURL("/worker.js") : "/worker.js", { updateViaCache: "none" });
  ready.catch(() => {});
  document.addEventListener("visibilitychange", () => { if (!document.hidden) void ready.then((one) => one.update()).catch(() => {}); });
}

/** An iPhone lays its keyboard over the page instead of making room for it. */
function fitKeyboard() {
  const seen = globalThis.visualViewport;
  if (!seen) return;
  const fit = () => {
    if (seen.scale > 1.01) return;
    document.documentElement.style.setProperty("--high", `${Math.round(seen.height)}px`);
    document.documentElement.classList.toggle("typing", innerHeight - seen.height > 120);
    if (seen.offsetTop) scrollTo(0, 0);
  };
  seen.addEventListener("resize", fit);
  seen.addEventListener("scroll", fit);
}

// ---- Chat.

const wide = matchMedia("(min-width: 60rem)");

async function chat(device) {
  const models = await (await ask(device, "/api/models")).json();
  if (!models.length) throw new Problem("no-model");

  let said = [];
  /** The saved chat on the screen, or nothing for a new one. */
  let current = "";
  /** This chat began or went on without being saved. */
  let loose = false;
  let stop = null;
  let answering = Promise.resolve();
  let chats = [];
  let looking = 0;

  // ---- What is on the screen.
  const choice = make("select", { className: "field", ariaLabel: "Model" }, ...models.map((one, place) => make("option", { value: place }, one.title)));
  const notice = make("p", { className: "notice", role: "status", hidden: true });
  const talk = make("div", { className: "talk", tabIndex: 0, ariaLabel: "Chat" });
  const live = make("div", { className: "live", role: "status" });
  const box = make("textarea", { rows: 1, placeholder: "Write a message", ariaLabel: "Message", maxLength: 50_000, enterKeyHint: matchMedia("(pointer: fine)").matches ? "send" : "enter" });
  const think = make("input", { type: "checkbox" });
  const go = make("button", { className: "go", type: "submit" });
  const form = make("form", { className: "write" }, box, make("div", { className: "row apart" }, make("label", { className: "row think" }, think, "Think First"), go));
  const awake = make("div", { className: "ready" }, house(48), make("span"));
  const search = make("input", { className: "field", type: "search", placeholder: "Search chats", ariaLabel: "Search Chats", autocomplete: "off", enterKeyHint: "search", maxLength: 200 });
  const list = make("ul", { className: "list" });
  const hint = make("p", { className: "hint", role: "status" });
  const getApp = button("Install the App", install, { className: "quiet" });
  getApp.prepend(sign("install"));
  const about = button("This Device", () => aboutDevice(device), { className: "quiet" });
  about.prepend(sign("device"));
  const drawer = make("dialog", { className: "drawer", ariaLabel: "Chats" });
  const side = make("nav", { className: "side", ariaLabel: "Chats" },
    make("div", { className: "row brand" }, house(40), make("span", {}, "AIDirectio"), round("close", "Close", () => drawer.close())),
    button("New Chat", () => { drawer.close(); void fresh(); }, { className: "button new" }), search, hint, list, make("div", { className: "foot" }, getApp, about));
  side.querySelector(".new").prepend(sign("add"));
  const place = make("aside");
  const room = make("section", { className: "room" },
    make("header", { className: "bar" }, round("menu", "Chats", () => { drawer.showModal(); void look(); }), choice, round("add", "New Chat", () => void fresh())), notice, talk, form);
  drawer.onclick = (event) => { if (event.target === drawer) drawer.close(); };
  const settle = () => { if (wide.matches) { drawer.close(); place.append(side); } else drawer.append(side); };
  wide.onchange = settle;
  settle();
  offered = () => { getApp.hidden = installed || !(offer || byHand()); };
  offered();
  show(make("div", { className: "home" }, place, room, drawer));

  function busy(yes) {
    go.replaceChildren(sign(yes ? "stop" : "send"));
    go.ariaLabel = go.title = yes ? "Stop" : "Send";
    go.classList.toggle("stop", yes);
    ready();
  }
  const ready = () => { go.disabled = !stop && !box.value.trim(); };
  const down = () => { talk.scrollTop = talk.scrollHeight; };
  const mineOf = (text) => make("p", { className: "mine" }, text);
  const answerOf = (text) => make("div", { className: "answer" }, ...format(text));
  /** `text` is something to know, `wait` that the AI is at work, `again` offers to ask the last question once more. */
  function tell(text = "", { look = false, wait = false, again = false } = {}) {
    if (wait) awake.lastChild.textContent = text;
    live.className = `live${look ? " look" : ""}`;
    live.replaceChildren(...(wait ? [awake] : text ? [make("p", {}, text)] : []), ...(again ? [button("Ask Again", () => question(true))] : []));
  }
  function draw() {
    const empty = make("div", { className: "empty arrive" }, house(144), make("h1", {}, "What's on Your Mind?"),
      make("p", { className: "soft" }, notice.hidden ? "This chat goes only to your computer at home and is saved there, encrypted. Nothing of it stays on this device." : "This chat goes only to your computer at home, and it's gone when you close this page."));
    talk.replaceChildren(...(said.length ? said.map((one) => (one.mine ? mineOf : answerOf)(one.text)) : [empty]), live);
    if (said.length) down();
    else talk.scrollTop = 0;
  }
  function open(id) {
    current = id;
    // Only to find the chat again if this page starts anew. It is gone with the tab.
    try { id ? sessionStorage.setItem("chat", id) : sessionStorage.removeItem("chat"); } catch { /* Then not. */ }
    for (const one of list.children) one.firstChild.ariaCurrent = String(one.dataset.id === id);
  }
  function clear() {
    said = [];
    loose = false;
    open("");
    tell();
    draw();
  }

  // ---- The saved chats. They are asked for whenever they are needed, and never kept.

  function notSaving(reason) {
    const text = NOT_SAVED[reason] ?? "";
    if (notice.textContent !== text) notice.textContent = text;
    notice.hidden = !text;
    search.hidden = Boolean(text);
    if (!text) return;
    chats = [];
    list.replaceChildren();
    hint.textContent = text;
    // The owner no longer wants this device to see it.
    if (reason === "chats-not-allowed" && current && !loose) clear();
    else if (!said.length) draw();
  }
  async function away(error) {
    if (word(error) !== "not-paired") return false;
    drawer.close();
    turn += 1;
    back = () => {};
    idle = () => true;
    await forget().catch(() => {});
    message(WORDS["not-paired"], main("Add This Device", start));
    return true;
  }
  /** Asks home about the saved chats. Gives nothing if that didn't work, and then says why. */
  async function wish(what, about = {}) {
    try {
      const answer = await (await ask(device, "/api/chats", { [what]: about })).json();
      const changed = !notice.hidden;
      notSaving("");
      hint.textContent = "";
      if (changed && !said.length) draw();
      return answer;
    } catch (error) {
      if (await away(error)) return undefined;
      if (word(error) in NOT_SAVED) notSaving(word(error));
      else hint.textContent = `${words(error)[0]}. ${words(error)[1]}`;
      return undefined;
    }
  }
  function drawList(found) {
    list.replaceChildren(...found.map((one) => {
      const name = make("button", { type: "button", className: "name", ariaCurrent: String(one.id === current), onclick: () => showChat(one.id) }, make("span", {}, one.name), one.place ? make("small", {}, one.place) : null);
      const line = make("li", {}, name, round("more", `Change ${one.name}`, () => change(one)));
      line.dataset.id = one.id;
      return line;
    }));
    if (!found.length) hint.textContent = search.value.trim() ? "No chat has these words." : "No saved chats yet. They're kept on your computer, not on this device.";
  }
  /** The list, or what the search finds. Only the newest question counts. */
  async function look() {
    const mine = ++looking;
    const text = search.value.trim();
    const answer = await wish(text ? "search" : "list", text ? { words: text } : {});
    if (!answer || mine !== looking) return;
    if (!text) chats = answer.chats;
    drawList(answer.chats);
  }
  let soon;
  search.oninput = () => { clearTimeout(soon); soon = setTimeout(look, 300); };

  function fill(answer) {
    said = answer.messages.map((one) => ({ mine: one.role === "user", text: one.text }));
    tell(answer.shortened ? "This chat is long. Only its newest part is shown here." : "", { again: said.at(-1)?.mine });
    draw();
  }
  async function showChat(id) {
    const answer = await wish("open", { id });
    if (!answer) return;
    stop?.abort();
    await answering;
    loose = false;
    open(id);
    fill(answer);
    const last = models.findIndex((one) => one.source === answer.model?.source && one.name === answer.model?.name);
    if (last >= 0) choice.value = last;
    drawer.close();
  }
  function change(one) {
    sheet("Rename This Chat", (close) => {
      const name = make("input", { className: "field", ariaLabel: "Name", value: one.name, maxLength: 80, required: true });
      const form = make("form", { className: "stack" }, name, make("div", { className: "row apart" }, button("Delete…", () => { close(); remove(one); }, { className: "button risky" }), make("button", { className: "button main" }, "Save")));
      form.onsubmit = async (event) => { event.preventDefault(); if (!name.value.trim()) return; close(); if (await wish("rename", { id: one.id, name: name.value })) await look(); };
      return [form];
    });
  }
  function remove(one) {
    sheet("Delete This Chat?", (close) => [
      make("p", {}, `“${one.name}” is deleted on your computer too. It can't be brought back.`),
      make("div", { className: "row apart" }, button("Keep It", close), button("Delete It", async () => {
        close();
        if (current === one.id) { stop?.abort(); await answering; }
        if (!(await wish("delete", { id: one.id }))) return;
        if (current === one.id) clear();
        await look();
      }, { className: "button risky" })),
    ]);
  }
  async function fresh() {
    stop?.abort();
    await answering;
    clear();
    void look();
    // On a phone, the keyboard would jump up.
    if (matchMedia("(pointer: fine)").matches) box.focus();
  }

  // ---- Asking.

  function question(again = false) {
    const text = again ? undefined : box.value.trim();
    if (stop || text === "") return;
    answering = answer(text);
  }
  /** Asks `text`, or the last question once more. It is saved at home if that is possible. */
  async function answer(text) {
    const mine = (stop = new AbortController());
    const again = text === undefined;
    if (!again) {
      if (!said.length) talk.replaceChildren(live);
      said.push({ mine: true, text });
      live.before(mineOf(text));
      box.value = "";
    }
    busy(true);
    tell("Your AI is getting ready…", { wait: true });
    down();
    let [written, note, trouble, end] = ["", "", "", null];
    // The question is safe at home.
    let kept = again;
    let shown;
    const hear = (piece) => {
      if (piece.chat) { open(piece.chat.id); kept = true; }
      if (piece.saved === false) note = "This answer couldn't be saved at home.";
      if (piece.problem) throw new Problem(piece.problem);
      if (piece.thinking && !written) awake.lastChild.textContent = "Thinking…";
      if (piece.text) {
        const below = talk.scrollHeight - talk.scrollTop - talk.clientHeight < 120;
        if (!shown) { live.before((shown = answerOf(""))); tell(); }
        shown.replaceChildren(...format((written += piece.text)));
        if (below) down();
      }
      if (piece.done) end = piece.done;
    };
    const { source, name } = models[choice.value];
    const how = { source, name, think: think.checked };
    try {
      if (!loose) try {
        await listen(device, "/api/chats/ask", { ...how, ...(current && { id: current }), ...(!again && { text }) }, mine.signal, hear);
      } catch (error) {
        // Once a chat has a name at home, a problem isn't about saving any more.
        if (kept !== again || !(word(error) in NOT_SAVED) || error instanceof Problem === false) throw error;
        loose = true;
        kept = false;
        open("");
        notSaving(word(error));
      }
      if (loose) await listen(device, "/api/chat", { ...how, messages: said.map((one) => ({ role: one.mine ? "user" : "assistant", content: one.text })) }, mine.signal, hear);
      if (!end) throw new Problem("answer-broke");
      note ||= end.cut_off ? "The answer got too long and was cut off." : end.shortened ? "The model no longer saw the start of this chat." : "";
    } catch (error) {
      if (error?.name !== "AbortError") trouble = word(error);
    }
    if (written.trim()) said.push({ mine: false, text: written });
    else {
      shown?.remove();
      if (!kept && !again) {
        said.pop();
        if (!box.value) box.value = text;
        draw();
      }
    }
    stop = null;
    busy(false);
    if (trouble === "not-paired") return void away(new Problem(trouble));
    const [title, more] = trouble ? (WORDS[trouble] ?? WORDS.failed) : [];
    tell(trouble ? `${title}. ${more}` : note, { look: Boolean(trouble), again: kept && !loose && said.at(-1)?.mine });
    down();
    if (kept && !loose) void look();
  }

  /** The computer may have changed something meanwhile, or broken off while this device slept. */
  async function refresh() {
    if (document.hidden || !room.isConnected) return;
    renew();
    await look();
    if (!current || loose || stop || !notice.hidden || !chats.length) return;
    const id = current;
    if (!search.value.trim() && !chats.some((one) => one.id === id)) return clear();
    const now = await wish("open", { id });
    if (!now || current !== id || stop) return;
    const same = now.messages.length === said.length && now.messages.every((one, at) => one.text === said[at].text);
    if (!same) fill(now);
  }

  form.onsubmit = (event) => { event.preventDefault(); if (stop) stop.abort(); else question(); };
  box.oninput = ready;
  box.onkeydown = (event) => {
    // On phones, Enter begins a new line.
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing && matchMedia("(pointer: fine)").matches) { event.preventDefault(); if (!stop) question(); }
  };
  idle = () => !stop && !box.value.trim() && !(loose && said.length) && !document.querySelector("dialog[open]");
  back = refresh;
  busy(false);
  draw();
  void look();
  let last;
  try { last = sessionStorage.getItem("chat"); } catch { /* Then not. */ }
  if (last) void showChat(last);
  else if (matchMedia("(pointer: fine)").matches) box.focus();
}

/** What to do when this page comes to the front again. */
let back = () => {};
document.addEventListener("visibilitychange", () => { if (!document.hidden) back(); });
addEventListener("online", () => back());

function aboutDevice(device) {
  sheet("This Device", (close) => [
    make("p", {}, `It chats with your computer at home, called “${location.hostname.split(".")[0]}” in your private network. Its keys stay in this ${installed ? "app" : "browser"}, and nobody can copy them out.`),
    make("p", { className: "soft" }, "Saved chats are kept only on your computer. Anyone who can unlock this device can read what it may see there."),
    make("p", { className: "small" }, make("a", { href: "/licenses.txt", target: "_blank" }, "Licenses")),
    make("div", { className: "row apart" }, button("Close", close), button("Remove This Device…", () => { close(); leave(device); }, { className: "button risky" })),
  ]);
}
function leave(device) {
  sheet("Remove This Device?", (close) => [
    make("p", {}, "It loses access to your AI and forgets its keys. Your saved chats stay on your computer. To use it again, add it with a new code."),
    make("div", { className: "row apart" }, button("Keep It", close), button("Remove It", async () => {
      close();
      // Without a connection, only this side forgets. The owner can still remove it at home.
      await ask(device, "/api/leave", {}).catch(() => {});
      await forget().catch(() => {});
      try { sessionStorage.clear(); } catch { /* Then it goes with the tab. */ }
      void start();
    }, { className: "button risky" })),
  ]);
}

// ---- The start.

const knock = () => message(["Knocking at Home", "Your computer is being reached. The first time can take a while."]);

async function add(code) {
  knock();
  return pair(code, (number) => message(["Compare This Number", "Your computer has to show the same number. If it does, allow this device there."], make("p", { className: "code" }, `${number.slice(0, 3)} ${number.slice(3)}`)));
}

let turn = 0;
async function start() {
  const mine = ++turn;
  back = () => {};
  idle = () => false;
  try {
    const code = /^#p=([\w-]{43})$/.exec(location.hash)?.[1];
    // The code must not stay in the address bar or the browser's history.
    if (location.hash) history.replaceState(null, "", "/");
    if (!globalThis.crypto?.subtle || !globalThis.TextDecoderStream || !AbortSignal.timeout) return message(WORDS.old);
    let device = code ? undefined : await load();
    if (code) await goOnHere();
    // A newer start has taken over, such as from another code.
    if (mine !== turn) return;
    if (!device) {
      idle = () => true;
      const found = code ?? (await findCode());
      if (mine !== turn) return;
      idle = () => false;
      device = await add(found);
    }
    if (mine !== turn) return;
    knock();
    try {
      await chat(device);
    } catch (error) {
      if (word(error) !== "away") throw error;
      // The network may just be waking up, so once more before anybody hears of it.
      await new Promise((done) => setTimeout(done, 1000));
      if (mine === turn) await chat(device);
    }
  } catch (error) {
    if (mine !== turn) return;
    const what = word(error);
    if (what === "not-paired") await forget().catch(() => {});
    const over = ["code-over", "code-used", "refused", "not-paired"].includes(what);
    message(words(error), main(over ? "Add This Device" : "Try Again", start));
    // Tries by itself once the way may be free again.
    if (!over) { idle = () => true; back = () => { renew(); void start(); }; }
  }
}
addEventListener("hashchange", () => { if (location.hash) void start(); });
keepShell();
fitKeyboard();
void start();
