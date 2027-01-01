// The keys of this device, and how it talks to the gateway at home. The other side is crates/gateway/src/phones.rs.
import { t } from "./language.js";

const coder = new TextEncoder();
const bytes = (text) => coder.encode(text);
const to64 = (data) => btoa(String.fromCharCode(...new Uint8Array(data))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const from64 = (text) => Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), (one) => one.charCodeAt(0));

/** Something went wrong; the message is the gateway's word for it. */
export class Problem extends Error {}
export const word = (error) => (error instanceof Problem ? error.message : "failed");

// ---- Keys. They stay in this browser, which can use them but never show them to anyone, not even to this page.

function database(job) {
  return new Promise((done, fail) => {
    const opening = indexedDB.open("aidirectio", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore("keys");
    opening.onerror = () => fail(opening.error);
    opening.onsuccess = () => {
      const work = opening.result.transaction("keys", "readwrite");
      const asked = job(work.objectStore("keys"));
      work.oncomplete = () => { opening.result.close(); done(asked.result); };
      work.onerror = work.onabort = () => { opening.result.close(); fail(work.error); };
    };
  });
}
export const load = () => database((keys) => keys.get("device"));
const save = (device) => database((keys) => keys.put(device, "device"));
export const forget = () => database((keys) => keys.delete("device"));

const mac = (key, text) => crypto.subtle.sign("HMAC", key, bytes(text));
const macKey = (raw) => crypto.subtle.importKey("raw", raw, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);

// ---- Asking the gateway.

export async function send(path, body, { signal } = {}) {
  let answer;
  try {
    answer = await fetch(path, {
      method: body ? "POST" : "GET", credentials: "same-origin", cache: "no-store", redirect: "error",
      headers: { "content-type": "application/json", "x-aidirectio": "1" }, body: body && JSON.stringify(body),
      // An answer may take long to begin. Everything else is quick, or home can't be reached.
      signal: signal ?? AbortSignal.timeout(40_000),
    });
  } catch (error) {
    if (error?.name === "AbortError") throw error;
    throw new Problem("away");
  }
  if (answer.ok) return answer;
  const problem = await answer.json().then((one) => one.problem, () => (answer.status === 502 ? "away" : "failed"));
  throw new Problem(problem ?? "failed");
}

async function signIn(device) {
  const { challenge } = await (await send("/api/challenge", {})).json();
  const text = `aidirectio session\n${challenge}`;
  const signature = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, device.key, bytes(text));
  await send("/api/session", { device: device.id, challenge, signature: to64(signature), proof: to64(await mac(device.second, text)) });
}

/** Signs in again if that has run out. */
export async function ask(device, path, body, settings) {
  try {
    return await send(path, body, settings);
  } catch (error) {
    if (word(error) !== "sign-in") throw error;
    await signIn(device);
    return send(path, body, settings);
  }
}

/** Gives `hear` an answer line by line, until its end. */
export async function listen(device, path, body, signal, hear) {
  const reply = await ask(device, path, body, { signal });
  const reader = reply.body.pipeThrough(new TextDecoderStream()).getReader();
  for (let rest = ""; ; ) {
    const { done, value } = await reader.read().catch((error) => { throw error?.name === "AbortError" ? error : new Problem("answer-broke"); });
    if (done) return;
    const lines = (rest + value).split("\n");
    rest = lines.pop();
    lines.filter(Boolean).forEach((line) => hear(JSON.parse(line)));
  }
}

// ---- What this device is.

const about = navigator.userAgent;
export const installed = matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
/** An iPad calls itself a Mac, but no Mac has a screen to touch. */
const pad = about.includes("iPad") || (about.includes("Macintosh") && navigator.maxTouchPoints > 1);
export const apple = about.includes("iPhone") || pad;
export const macSafari = !apple && about.includes("Macintosh") && about.includes("Safari") && !/Chrome|Chromium|Edg|Firefox/.test(about);

function nameOfDevice() {
  const kinds = [["iPhone", "iPhone"], ["Android", /Mobile/.test(about) ? t("Android Phone") : t("Android Tablet")], ["Windows", t("Windows PC")], ["CrOS", "Chromebook"], ["Mac", "Mac"], ["Linux", t("Linux PC")]];
  const kind = pad ? "iPad" : (kinds.find(([sign]) => about.includes(sign))?.[1] ?? t("Device"));
  // An installed app on an iPhone or a Mac has keys of its own, so the owner may see the same device twice.
  return installed ? t("{kind} (App)", { kind }) : kind;
}

// ---- Pairing.

/** What a QR code holds, made from the code that was typed; nothing if that can't be one. */
export async function fromTyped(typed) {
  const code = typed.toUpperCase().replace(/[\s-]/g, "").replaceAll("O", "0").replace(/[IL]/g, "1");
  if (!/^[0-9A-HJKMNP-TV-Z]{28}$/.test(code)) return undefined;
  return to64(await crypto.subtle.digest("SHA-256", bytes(`aidirectio code\n${code}`)));
}

/** Asks to be added. `compare` gets the number that the owner has to compare. */
export async function pair(code, compare) {
  const secret = from64(code);
  if (secret.length !== 32) throw new Problem("code-over");
  const pairKey = await macKey(secret);
  const { privateKey, publicKey } = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign", "verify"]);
  const key = to64(await crypto.subtle.exportKey("raw", publicKey));
  const name = nameOfDevice();
  const second = await macKey(await mac(pairKey, `aidirectio device\n${key}`));
  const asking = { key, name, proof: to64(await mac(pairKey, `aidirectio pair\n${key}\n${name}`)) };
  const digits = new DataView(await mac(pairKey, `aidirectio number\n${key}\n${name}`)).getUint32(0) % 1_000_000;
  for (let shown = false; ; shown = true) {
    const answer = await (await send("/api/pair", asking)).json();
    if (answer.device) {
      const device = { id: answer.device, key: privateKey, second };
      await save(device);
      // Asks the browser not to throw the keys away when it needs room.
      void navigator.storage?.persist?.();
      return device;
    }
    if (!shown) compare(String(digits).padStart(6, "0"));
    await new Promise((done) => setTimeout(done, 1000));
  }
}
