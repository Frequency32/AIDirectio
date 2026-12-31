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

const UNCHANGED = "Nothing was changed.";
const problems: Record<string, [title: string, text: string]> = {
  offline: ["The Download Stopped", "Check your internet connection and try again. It goes on where it stopped."],
  "not-genuine": ["The Download Isn't Genuine", `The file isn't the one that was published, so it was deleted. ${UNCHANGED} Try again; if this comes back, don't use it.`],
  "disk-full": ["Not Enough Disk Space", `Installing needs about 8 GB of free space for a while, and 3 GB afterwards. ${UNCHANGED}`],
  disk: ["The Disk Can't Be Used", `AIDirectio couldn't read or write the download. ${UNCHANGED}`],
  "no-password": ["Your Password Is Needed", `The password window was closed, or the password wasn't accepted. ${UNCHANGED} The download is kept.`],
  "no-helper": ["A Part of AIDirectio Is Missing", `The program that makes system changes can't be found. Install AIDirectio again. ${UNCHANGED}`],
  busy: ["Already Working on It", "Another installation or removal is still running. Wait until it's done, then try again."],
  "model-disk-full": ["Not Enough Disk Space", `While a model is being installed it needs its size twice, and 1 GB more. Free some space, then try again. ${UNCHANGED}`],
  "file-disk-full": ["Not Enough Disk Space", "There isn't enough room for a copy of this file. Free some space, or choose another folder for models."],
  "folder-disk-full": ["Not Enough Disk Space", `Your models don't fit in this folder. ${UNCHANGED}`],
  "folder-missing": ["The Folder for Models Is Missing", "The drive with your models doesn't seem to be connected. Connect it and try again, or change the folder below."],
  "bad-folder": ["Models Can't Go There", `Choose a folder on a drive for data, for example under /mnt. Home folders, system folders, USB sticks and links don't work. ${UNCHANGED}`],
  "unsuitable-drive": ["This Drive Doesn't Suit", `It can't keep files closed to other people on this computer. Drives formatted for Windows are like that. ${UNCHANGED}`],
  "folder-taken": ["The Name Is Taken", `There is already something called aidirectio-models in this folder, and it isn't ours. ${UNCHANGED}`],
  "search-offline": ["No Answer", "Check your internet connection and try again."],
  "not-found": ["Not Found", "There is no such model, or it isn't open to everyone. Check the name."],
  "not-a-name": ["That Can't Be a Name", "Type it as it's written on the website, for example qwen3.5:9b."],
  "not-supported": ["This Model Can't Be Used", "AIDirectio needs a model in one .gguf file that is open to everyone. Cloud models, models in several parts and models that need an account don't work."],
  "too-new": ["This Model Is Too New", "It needs a newer Ollama than the one AIDirectio is tested with. It will work after an update."],
  "not-a-model": ["Not a Model File", "Choose a file that ends in .gguf and holds a whole model."],
  "file-unreadable": ["The File Can't Be Read", "Check that it's still there and that you may open it."],
  "unusable-model": ["Ollama Can't Use This Model", "The file is broken or of a kind Ollama doesn't know. It was not added."],
  "engine-away": ["The Engine Doesn't Answer", "Look under Engines and Models to see whether it's installed and up to date. Then try again."],
  "engine-refused": ["Ollama Couldn't Take the Model", "The disk may be full. Free some space, then try again. The download is kept."],
  "unknown-model": ["This Model Isn't on the List", "AIDirectio installs only models it knows. Update AIDirectio, then try again."],
  "no-password-store": ["No Password Store Found", "AIDirectio keeps the key to your chats in your system's password store, and this system has none that answers. Install GNOME Keyring or KWallet, log in again, then try again."],
  "password-store-locked": ["Your Password Store Is Locked", "It holds the key to your chats. Unlock it when your system asks, then try again."],
  "chat-key-missing": ["The Key to Your Chats Is Missing", "Your chats are still here, but the key that opens them is no longer in your system's password store. If you have a backup of the store, restore it. Otherwise you can only delete all chats in Settings and start again."],
  "chat-unreadable": ["This Chat Can't Be Opened", "Its file is damaged or was changed. The file was left as it is."],
  "chat-gone": ["This Chat Is Gone", "It may have been deleted already."],
  "chat-disk": ["Your Chats Can't Be Saved", "The disk may be full or not writable. Free some space, then try again."],
  "chat-busy": ["Another Answer Is Being Written", "Wait until it's done, or stop it. Then try again."],
  "answer-broke": ["The Answer Broke Off", "The engine stopped in the middle. What it had written is kept."],
  "model-not-starting": ["The Model Didn't Start", "There may not be enough free memory. Close other big programs, or choose a smaller model. If you changed the engine's Advanced Options, set them back to Automatic."],
  "bad-option": ["An Option Has a Value That Doesn't Work", "Open the engine's Advanced Options under Engines and Models, and correct it or set it back to Automatic."],
  "precision-needs-flash": ["These Two Options Don't Work Together", "A smaller context precision needs Flash Attention. Turn Flash Attention on, or set the precision to Full."],
  "message-too-long": ["This Message Is Too Long", "Shorten it, or send it in parts."],
  "engine-not-starting": ["This Engine Doesn't Run Here", "Its program didn't start on this system, so it was removed again. Your other engines and your models are as before."],
  "engine-disk-full": ["Not Enough Disk Space", `Installing needs up to 5 GB of free space for a while. ${UNCHANGED}`],
  "engine-missing": ["This Engine Isn't Installed", "Install it first, then choose it."],
  "only-ollama": ["This Model Works Only with Ollama", "Its file doesn't say how a chat is written for it, and only Ollama knows. Choose another model, or choose Ollama under Engines and Models."],
  "tailscale-failed": ["That Didn't Work with Tailscale", "Your system's package manager or Tailscale reported a problem. Check your internet connection, install your system's updates, then try again."],
  "system-not-supported": ["Not Possible on This System", "AIDirectio can install Tailscale on Fedora, Debian, Ubuntu and Arch. Install it the way tailscale.com describes for your system, then come back."],
  "door-failed": ["The Door Stayed Closed", "Something didn't work on the way, so everything was closed again. Check that Tailscale is connected and allows certificates, then try again."],
  "no-certificate": ["Your Private Page Isn't Ready Yet", "Tailscale may still be getting the certificate. Wait a few minutes, then check again. Every other program on this computer stays closed to your devices meanwhile."],
  "door-closed": ["The Door Is Closed", "Let your devices in first."],
  "code-over": ["This Code Ran Out", "Choose Add a Device again for a new one."],
  "too-many-devices": ["Too Many Devices", "Remove one you no longer use first."],
  "no-browser": ["The Page Didn't Open", "No web browser could be opened. Try again in a moment."],
  "no-sign-in-page": ["The Page Didn't Open", "Tailscale's page to sign in isn't ready, or no web browser could be opened. Try again in a moment."],
  "no-newer-version": ["Nothing Newer to Install", "The newest version is installed already."],
  "update-failed": ["The Update Wasn't Installed", "Your system's package manager reported a problem. Check your internet connection, install your system's updates, then try again."],
  "log-disk": ["The Log Wasn't Saved", "Choose another folder, one that you may write to."],
  "not-starting": ["Ollama Didn't Start", "It was installed but didn't answer, so everything was put back as it was."],
};

export const PROBLEMS = Object.keys(problems);

/** What went wrong, in plain words. `undefined` if the user stopped it, which is no problem. */
export function explainProblem(problem: unknown): [title: string, text: string] | undefined {
  if (problem === "cancelled") return undefined;
  // For the log in Settings. It takes only short names, never text.
  if (real) void invoke("note_problem", { word: String(problem) }).catch(() => {});
  return problems[String(problem)] ?? ["That Didn't Work", "Something unexpected went wrong. Try again."];
}
