// The way in for a device that isn't added yet: with the camera, or with a code that is typed.
import { apple, fromTyped, installed, macSafari } from "./home.js";
import { t, w } from "./language.js";
import { languageButton } from "./languages.js";
import { button, main, make, message, show, sign, steps } from "./parts.js";

const WHERE = w("On your computer at home, open AIDirectio, go to Devices and choose Add a Device.");

/** How to install this page as an app where the browser has no button for it. */
export const byHand = () =>
  apple ? steps(t("Tap {share} Share. If you don't see it, it's in the … menu.").split(/(\{share\})/).map((part) => (part === "{share}" ? sign("share") : part)), t("Choose Add to Home Screen, then Add."))
  : macSafari ? steps(t("In Safari's menu, choose File, then Add to Dock.")) : undefined;

/** An app installed with Safari doesn't get the keys that Safari has. So it is installed first, and added then. */
const separate = !installed && (apple || macSafari);
/** One text for an iPhone or iPad, one for a Mac. */
const either = (phone, mac) => t(apple ? phone : mac);

/** The code from the camera or the keyboard. */
export const findCode = () => new Promise((found) => {
  function start() {
    const ways = make("div", { className: "stack ways" }, navigator.mediaDevices ? main(t("Scan the Code"), camera) : null, button(t("Type the Code"), type));
    if (!separate) return message([t("Add This Device"), t(WHERE)], ways, languageButton(start));
    message([either(w("Put It on Your Home Screen First"), w("Put It in Your Dock First")), t("Then it opens like any app, and Safari can't forget this device after a quiet week.")],
      byHand(), make("p", { className: "soft" }, either(w("Next, open AIDirectio from the Home Screen and scan the code there."), w("Next, open AIDirectio from the Dock and scan the code there."))),
      button(t("Go On in Safari Instead"), () => message([t("Add This Device"), t(WHERE)], ways)), languageButton(start));
  }

  function type() {
    const box = make("textarea", { className: "field typed", rows: 2, name: "code", enterKeyHint: "go", autocomplete: "off", autocapitalize: "characters", spellcheck: false, maxLength: 60, required: true, placeholder: "0000 0000 0000 0000" });
    const wrong = make("p", { className: "look", role: "alert" });
    // In groups of four, as the computer shows it. Not while something in the middle is being changed.
    box.oninput = () => {
      wrong.textContent = "";
      if (box.selectionStart !== box.value.length) return;
      box.value = box.value.toUpperCase().replace(/[^0-9A-Z]/g, "").replace(/(.{4})(?=.)/g, "$1 ");
    };
    const form = make("form", { className: "stack ways" }, make("label", { className: "stack tight" }, make("strong", {}, t("Code")), box), wrong, make("button", { className: "button main" }, t("Continue")), button(t("Back"), start));
    box.onkeydown = (event) => { if (event.key === "Enter") { event.preventDefault(); form.requestSubmit(); } };
    form.onsubmit = async (event) => {
      event.preventDefault();
      const code = await fromTyped(box.value);
      if (code) return found(code);
      wrong.textContent = t("That isn't the whole code. It has 7 groups of 4 letters and digits.");
      box.focus();
    };
    message([t("Type the Code"), t("On your computer at home, open AIDirectio, go to Devices and choose Add a Device. Then open No Camera? Type a Code Instead.")], form);
    box.focus();
  }

  async function camera() {
    const video = make("video", { playsInline: true, muted: true, ariaLabel: t("What the camera sees") });
    const hint = make("p", { className: "soft", role: "status" }, t("The picture stays on this device."));
    let stream;
    let over = false;
    const end = () => { over = true; stream?.getTracks().forEach((track) => track.stop()); };
    const leave = (next) => () => { end(); next(); };
    show(make("div", { className: "middle" }, make("h1", {}, t("Point at the Code")), make("div", { className: "finder" }, video), hint, make("div", { className: "row" }, button(t("Back"), leave(start)), button(t("Type the Code"), leave(type)))));
    try {
      const [{ decodeQR }, given] = await Promise.all([import("./qr/decode.js"), navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: "environment", width: { ideal: 1280 }, height: { ideal: 720 } } })]);
      stream = given;
      if (over) return end();
      video.srcObject = stream;
      await video.play();
      const canvas = make("canvas");
      const brush = canvas.getContext("2d", { willReadFrequently: true });
      while (!over && video.isConnected) {
        await new Promise((done) => setTimeout(done, 120));
        const side = Math.min(video.videoWidth, video.videoHeight);
        if (!side || over) continue;
        // The square that is on the screen.
        canvas.width = canvas.height = Math.min(side, 720);
        brush.drawImage(video, (video.videoWidth - side) / 2, (video.videoHeight - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
        let text;
        try { text = decodeQR(brush.getImageData(0, 0, canvas.width, canvas.height)); } catch { continue; }
        const [, host, code] = /^https:\/\/([^/]+)\/#p=([\w-]{43})$/.exec(text) ?? [];
        if (host === location.host) { end(); return found(code); }
        hint.className = "look";
        hint.textContent = host ? t("That's the code of another computer.") : t("That code isn't from AIDirectio. Scan the one under Devices on your computer.");
      }
      end();
    } catch (error) {
      if (over) return;
      end();
      const none = error?.name === "NotFoundError";
      message([none ? t("No Camera Found") : t("The Camera Can't Be Used"), none ? t("You can type the code instead.") : t("Allow it for this page in your browser's settings, or type the code instead.")], make("div", { className: "stack ways" }, main(t("Type the Code"), type), button(t("Back"), start)));
    }
  }
  start();
});

/** A code from the address: the phone's own camera opened this page. Where an app would need its own keys, it asks first. */
export const goOnHere = () => new Promise((yes) => {
  if (!separate) return yes(true);
  const draw = () => message([either(w("Put It on Your Home Screen First?"), w("Put It in Your Dock First?")), either(w("An app on the Home Screen opens faster, and Safari can't forget this device after a quiet week. It has to be added on its own, so install it before you add this device."), w("An app in the Dock opens faster, and Safari can't forget this device after a quiet week. It has to be added on its own, so install it before you add this device."))],
    byHand(), make("p", { className: "soft" }, either(w("Then open AIDirectio from the Home Screen, choose Scan the Code, and scan it again there."), w("Then open AIDirectio from the Dock, choose Scan the Code, and scan it again there."))), button(t("Go On in Safari Instead"), () => yes(true)), languageButton(draw));
  draw();
});
