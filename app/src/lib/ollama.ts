import { t, w } from "./language.svelte";
import { Channel, invoke } from "@tauri-apps/api/core";
import { real } from "./computer";

export type Progress = { stage: "downloading" | "checking" | "copying"; bytes: number; total: number } | { stage: "installing" };

export const ollamaVersion = () => invoke<string | null>("ollama_version");
export const cancelInstall = () => invoke<void>("cancel_install");
export const removeOllama = (models: boolean) => invoke<void>("remove_ollama", { models });
export const ollamaOutdated = () => invoke<boolean>("ollama_outdated");
export const updateParts = () => invoke<void>("update_ollama_parts");
export function installOllama(tell: (progress: Progress) => void) {
  const progress = new Channel<Progress>();
  progress.onmessage = tell;
  return invoke<void>("install_ollama", { progress });
}

const problems: Record<string, [title: string, text: string]> = {
  offline: [w("The Download Stopped"), w("Check your internet connection and try again. It goes on where it stopped.")],
  "not-genuine": [w("The Download Isn't Genuine"), w("The file isn't the one that was published, so it was deleted. Nothing was changed. Try again; if this comes back, don't use it.")],
  "disk-full": [w("Not Enough Disk Space"), w("Installing needs about 8 GB of free space for a while, and 3 GB afterwards. Nothing was changed.")],
  disk: [w("The Disk Can't Be Used"), w("AIDirectio couldn't read or write the download. Nothing was changed.")],
  "no-password": [w("Your Password Is Needed"), w("The password window was closed, or the password wasn't accepted. Nothing was changed. The download is kept.")],
  "no-helper": [w("A Part of AIDirectio Is Missing"), w("The program that makes system changes can't be found. Install AIDirectio again. Nothing was changed.")],
  busy: [w("Already Working on It"), w("Another installation or removal is still running. Wait until it's done, then try again.")],
  "model-disk-full": [w("Not Enough Disk Space"), w("While a model is being installed it needs its size twice, and 1 GB more. Free some space, then try again. Nothing was changed.")],
  "file-disk-full": [w("Not Enough Disk Space"), w("There isn't enough room for a copy of this file. Free some space, or choose another folder for models.")],
  "folder-disk-full": [w("Not Enough Disk Space"), w("Your models don't fit in this folder. Nothing was changed.")],
  "folder-missing": [w("The Folder for Models Is Missing"), w("The drive with your models doesn't seem to be connected. Connect it and try again, or change the folder below.")],
  "bad-folder": [w("Models Can't Go There"), w("Choose a folder on a drive for data, for example under /mnt. Home folders, system folders, USB sticks and links don't work. Nothing was changed.")],
  "unsuitable-drive": [w("This Drive Doesn't Suit"), w("It can't keep files closed to other people on this computer. Drives formatted for Windows are like that. Nothing was changed.")],
  "folder-taken": [w("The Name Is Taken"), w("There is already something called aidirectio-models in this folder, and it isn't ours. Nothing was changed.")],
  "search-offline": [w("No Answer"), w("Check your internet connection and try again.")],
  "not-found": [w("Not Found"), w("There is no such model, or it isn't open to everyone. Check the name.")],
  "not-a-name": [w("That Can't Be a Name"), w("Type it as it's written on the website, for example qwen3.5:9b.")],
  "not-supported": [w("This Model Can't Be Used"), w("AIDirectio needs a model in one .gguf file that is open to everyone. Cloud models, models in several parts and models that need an account don't work.")],
  "too-new": [w("This Model Is Too New"), w("It needs a newer Ollama than the one AIDirectio is tested with. It will work after an update.")],
  "not-a-model": [w("Not a Model File"), w("Choose a file that ends in .gguf and holds a whole model.")],
  "file-unreadable": [w("The File Can't Be Read"), w("Check that it's still there and that you may open it.")],
  "unusable-model": [w("Ollama Can't Use This Model"), w("The file is broken or of a kind Ollama doesn't know. It was not added.")],
  "engine-away": [w("The Engine Doesn't Answer"), w("Look under Engines and Models to see whether it's installed and up to date. Then try again.")],
  "engine-refused": [w("Ollama Couldn't Take the Model"), w("The disk may be full. Free some space, then try again. The download is kept.")],
  "unknown-model": [w("This Model Isn't on the List"), w("AIDirectio installs only models it knows. Update AIDirectio, then try again.")],
  "no-password-store": [w("No Password Store Found"), w("AIDirectio keeps the key to your chats in your system's password store, and this system has none that answers. Install GNOME Keyring or KWallet, log in again, then try again.")],
  "password-store-locked": [w("Your Password Store Is Locked"), w("It holds the key to your chats. Unlock it when your system asks, then try again.")],
  "chat-key-missing": [w("The Key to Your Chats Is Missing"), w("Your chats are still here, but the key that opens them is no longer in your system's password store. If you have a backup of the store, restore it. Otherwise you can only delete all chats in Settings and start again.")],
  "chat-unreadable": [w("This Chat Can't Be Opened"), w("Its file is damaged or was changed. The file was left as it is.")],
  "chat-gone": [w("This Chat Is Gone"), w("It may have been deleted already.")],
  "chat-disk": [w("Your Chats Can't Be Saved"), w("The disk may be full or not writable. Free some space, then try again.")],
  "chat-busy": [w("Another Answer Is Being Written"), w("Wait until it's done, or stop it. Then try again.")],
  "answer-broke": [w("The Answer Broke Off"), w("The engine stopped in the middle. What it had written is kept.")],
  "model-not-starting": [w("The Model Didn't Start"), w("There may not be enough free memory. Close other big programs, or choose a smaller model. If you changed the engine's Advanced Options, set them back to Automatic.")],
  "bad-option": [w("An Option Has a Value That Doesn't Work"), w("Open the engine's Advanced Options under Engines and Models, and correct it or set it back to Automatic.")],
  "precision-needs-flash": [w("These Two Options Don't Work Together"), w("A smaller context precision needs Flash Attention. Turn Flash Attention on, or set the precision to Full.")],
  "message-too-long": [w("This Message Is Too Long"), w("Shorten it, or send it in parts.")],
  "engine-not-starting": [w("This Engine Doesn't Run Here"), w("Its program didn't start on this system, so it was removed again. Your other engines and your models are as before.")],
  "engine-disk-full": [w("Not Enough Disk Space"), w("Installing needs up to 5 GB of free space for a while. Nothing was changed.")],
  "engine-missing": [w("This Engine Isn't Installed"), w("Install it first, then choose it.")],
  "only-ollama": [w("This Model Works Only with Ollama"), w("Its file doesn't say how a chat is written for it, and only Ollama knows. Choose another model, or choose Ollama under Engines and Models.")],
  "tailscale-failed": [w("That Didn't Work with Tailscale"), w("Your system's package manager or Tailscale reported a problem. Check your internet connection, install your system's updates, then try again.")],
  "system-not-supported": [w("Not Possible on This System"), w("AIDirectio can install Tailscale on Fedora, Debian, Ubuntu and Arch. Install it the way tailscale.com describes for your system, then come back.")],
  "door-failed": [w("The Door Stayed Closed"), w("Something didn't work on the way, so everything was closed again. Check that Tailscale is connected and allows certificates, then try again.")],
  "no-certificate": [w("Your Private Page Isn't Ready Yet"), w("Tailscale may still be getting the certificate. Wait a few minutes, then check again. Every other program on this computer stays closed to your devices meanwhile.")],
  "door-closed": [w("The Door Is Closed"), w("Let your devices in first.")],
  "code-over": [w("This Code Ran Out"), w("Choose Add a Device again for a new one.")],
  "too-many-devices": [w("Too Many Devices"), w("Remove one you no longer use first.")],
  "no-browser": [w("The Page Didn't Open"), w("No web browser could be opened. Try again in a moment.")],
  "no-sign-in-page": [w("The Page Didn't Open"), w("Tailscale's page to sign in isn't ready, or no web browser could be opened. Try again in a moment.")],
  "no-newer-version": [w("Nothing Newer to Install"), w("The newest version is installed already.")],
  "update-failed": [w("The Update Wasn't Installed"), w("Your system's package manager reported a problem. Check your internet connection, install your system's updates, then try again.")],
  "log-disk": [w("The Log Wasn't Saved"), w("Choose another folder, one that you may write to.")],
  "language-disk": [w("The Language Wasn't Saved"), w("Your disk may be full or not writable. Free some space, then try again.")],
  "not-starting": [w("Ollama Didn't Start"), w("It was installed but didn't answer, so everything was put back as it was.")],
};

export const PROBLEMS = Object.keys(problems);

/** What went wrong, in plain words. `undefined` if the user stopped it, which is no problem. */
export function explainProblem(problem: unknown): [title: string, text: string] | undefined {
  if (problem === "cancelled") return undefined;
  // For the log in Settings. It takes only short names, never text.
  if (real) void invoke("note_problem", { word: String(problem) }).catch(() => {});
  const [title, text] = problems[String(problem)] ?? [w("That Didn't Work"), w("Something unexpected went wrong. Try again.")];
  return [t(title), t(text)];
}
