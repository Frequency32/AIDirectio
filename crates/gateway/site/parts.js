// What every screen is made of. Text is always put in as text, never as HTML.
import { t } from "./language.js";
import { CATHEDRAL, DOOR } from "./cathedral.js";

/** An element with text or other elements inside. */
export function make(kind, settings = {}, ...inside) {
  const one = document.createElement(kind);
  for (const [name, value] of Object.entries(settings)) one[name] = value;
  one.append(...inside.filter((part) => part != null && part !== false));
  return one;
}

function drawing(kind, settings, ...inside) {
  const one = document.createElementNS("http://www.w3.org/2000/svg", kind);
  for (const [name, value] of Object.entries(settings)) one.setAttribute(name, value);
  one.append(...inside);
  return one;
}

// From Lucide, like the signs in the desktop app.
const SIGNS = {
  menu: "M4 5h16M4 12h16M4 19h16",
  add: "M5 12h14M12 5v14",
  send: "m5 12 7-7 7 7M12 19V5",
  stop: "M8 8h8v8H8z",
  more: "M12 12h.01M12 5h.01M12 19h.01",
  close: "M18 6 6 18M6 6l12 12",
  install: "M12 15V3M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5",
  share: "M12 2v13M16 6l-4-4-4 4M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8",
  device: "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20M12 16v-4M12 8h.01",
  open: "m6 9 6 6 6-6",
  language: "m5 8 6 6M4 14l6-6 2-3M2 5h12M7 2h1M22 22l-5-10-5 10M14 18h6",
  secret: "M14 18a2 2 0 0 0-4 0M19 11l-2.11-6.657a2 2 0 0 0-2.752-1.148l-1.276.61A2 2 0 0 1 12 4H8.5a2 2 0 0 0-1.925 1.456L5 11M2 11h20M17 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6M7 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6",
  check: "M20 6 9 17l-5-5",
  camera: "M14 4a2 2 0 0 1 1.76 1.05l.48.9A2 2 0 0 0 18 7h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2h2a2 2 0 0 0 1.76-1.05l.48-.9A2 2 0 0 1 10 4zM12 10a3 3 0 1 0 0 6 3 3 0 0 0 0-6",
};
export const sign = (name) => drawing("svg", { class: "sign", viewBox: "0 0 24 24", "aria-hidden": "true" }, drawing("path", { d: SIGNS[name] }));

/** The house with its lit door. While `awake`, its light breathes: the AI is getting ready. */
export function house(size) {
  const stops = (...all) => all.map(([offset, color, opacity = 1]) => drawing("stop", { offset, "stop-color": color, "stop-opacity": opacity }));
  const one = drawing("svg", { class: "house", width: size, height: size, viewBox: "-14 -18 92 92", "aria-hidden": "true" },
    drawing("defs", {},
      drawing("linearGradient", { id: "brass", gradientUnits: "userSpaceOnUse", x1: 0, y1: 0, x2: 48, y2: 60 }, ...stops([0, "#fbf0cf"], [0.45, "#d8b873"], [1, "#98742f"])),
      drawing("radialGradient", { id: "ground", cy: 0.35, r: 0.75 }, ...stops([0, "#23604b"], [0.6, "#0f3227"], [1, "#071712"])),
      drawing("radialGradient", { id: "glow" }, ...stops([0, "#ffd98a", 0.75], [1, "#ffd98a", 0]))),
    drawing("circle", { cx: 32, cy: 28, r: 45, fill: "url(#ground)" }),
    drawing("circle", { cx: 32, cy: 28, r: 42.5, fill: "none", stroke: "url(#brass)" }),
    drawing("circle", { class: "glow", cx: 32, cy: 43, r: 19, fill: "url(#glow)" }),
    drawing("path", { d: CATHEDRAL, fill: "url(#brass)", "fill-rule": "evenodd" }),
    drawing("path", { d: DOOR, fill: "#ffe6ae" }));
  return one;
}

export const button = (text, onclick, settings = {}) => make("button", { type: "button", className: "button", onclick, ...settings }, text);
export const main = (text, onclick) => button(text, onclick, { className: "button main" });
/** A round button with a sign only. */
export const round = (name, label, onclick) => make("button", { type: "button", className: "round", ariaLabel: label, title: label, onclick }, sign(name));

const page = document.getElementById("page");
export const show = (...inside) => page.replaceChildren(...inside);

/** One thought per screen: the house, a title, a sentence, and what to do. */
export function message([title, text], ...more) {
  const heading = make("h1", { tabIndex: -1 }, title);
  show(make("div", { className: "middle arrive" }, house(112), make("div", { className: "words", role: "status" }, heading, make("p", { className: "soft" }, text)), ...more));
}

/** A question or some words above the page. `close` is given to whoever fills it. */
export function sheet(title, fill, className = "") {
  const box = make("dialog", { className: `sheet ${className}`, ariaLabel: title });
  const close = () => box.close();
  box.append(make("div", { className: "row apart" }, make("h2", {}, title), round("close", t("Close"), close)), ...fill(close));
  // A click beside it closes it too.
  box.onclick = (event) => { if (event.target === box) close(); };
  box.onclose = () => box.remove();
  document.body.append(box);
  box.showModal();
  return box;
}

/** One of several, in our own look: the system's list looks foreign. Each choice has a `value`, a `name`, and if wanted a
 *  `note` and the `lang` of its name. `choose` may give a reason why not now; then the list stays. */
export function pick(title, choices, now, choose) {
  return sheet(title, (close) => {
    const why = make("p", { className: "look", role: "status", hidden: true });
    const press = async (value) => {
      why.textContent = (value !== now && (await choose(value))) || "";
      why.hidden = !why.textContent;
      if (why.hidden) close();
      else why.scrollIntoView({ block: "nearest" });
    };
    const line = ({ value, name, note, lang = "" }) => make("li", {}, make("button", { type: "button", ariaCurrent: String(value === now), onclick: () => press(value) },
      make("span", {}, make("span", { lang }, name), note && make("small", {}, note)), value === now && sign("check")));
    return [why, make("ul", { className: "choices" }, ...choices.map(line))];
  });
}

export const steps = (...all) => make("ol", { className: "steps" }, ...all.map((one) => make("li", {}, ...[one].flat())));
