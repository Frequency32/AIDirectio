# Threat model

What AIDirectio protects, from whom, and how. **Nothing here is built unless its status says "built".** Update this file in the same commit as any change to what it describes.

## What we protect
1. Chats, and any files added to them later.
2. Keys: device keys, the chat encryption key, VPN keys.
3. The home computer and network: the app must never become a way in.
4. The owner's hardware: nobody else may use it.
5. Facts about the owner: home address on the internet, device names, when they chat.

## The path of a message
Phone → private network (Tailscale or WireGuard) → gateway → AI engine. The phone, the gateway and the engine don't trust each other just because a connection arrived: the gateway checks a device key on every request, even inside the private network.

## Threats and answers

| # | Threat | Answer | Status |
|---|---|---|---|
| 1 | A stranger on the internet finds the AI | Neither the gateway nor the engine has a network port: each has a network of its own with nothing in it, and is reached through a socket file | Built for the gateway and all three engines |
| 2 | Someone on the home Wi-Fi uses the AI | Same as 1, plus a device key | Built: the door for other devices is reached only through Tailscale, never from the home Wi-Fi itself |
| 3 | A web page open at home talks to the gateway or tricks it with its own domain name (DNS rebinding) | The gateway has no network port, so a browser can't reach it. Through Tailscale it can, so there every request needs a header that other websites can't send, requests marked as coming from another website are refused, and the sign-in cookie never goes along with them. With a foreign name the certificate is wrong, so the browser stops | Built; checked again in the review of 31 December 2026 |
| 4 | A web page at home talks to the engine directly | Engine's own origin checks stay on; the engine is closed off entirely (decision A) | Built for all three |
| 5 | Another person or program on the same computer uses an engine directly | Engine key where one exists; Ollama has none, so it is closed off (decision A). llama.cpp and KoboldCpp are closed off the same way, with no key: only the gateway's user may open their socket files. The gateway's socket file opens only for the user who installed AIDirectio | Built for all three |
| 6 | The Tailscale account is taken over | Being in the network isn't enough: a device key approved at home is needed too | Built: allowed by the owner at home after comparing a number; signing in needs two keys that never leave the browser |
| 7 | A pairing code is photographed or reused | Works once, for 5 minutes; the owner compares a number and approves at the computer. Names with invisible signs are refused. For devices without a camera there is a second code to type, 140 random bits long; whichever is used first ends the other | Built |
| 8 | A phone is lost or stolen | Key in Android's hardware-backed store; one click at home removes access | Removing: built. Android app: both device keys are in the phone's key store and work only shortly after a fingerprint or the screen lock; the app locks itself after a minute away, writes no chats to the phone, and blocks screenshots. Whoever holds the unlocked phone sees the saved chats too, if the owner allowed that for it. Tailscale's keys are locked with a key in the same store and left out of backups. Tried on a virtual phone |
| 9 | A paired device tries to do more than chat | Remote keys can only chat. Everything not listed as allowed is refused. Saved chats need a switch per device, off by default | Built. An allowed device can list, open, search, rename and delete saved chats and ask in them, nothing else; it can't write an answer itself. The chat key stays in the owner's password store: the gateway only passes on single questions to the desktop app and never gets the key |
| 10 | The disk or computer is stolen | Chats encrypted; key in the system's password store. Full-disk encryption is still recommended | Built: XChaCha20-Poly1305, one file per chat, searched in memory without an index on the disk, names and times included; a changed or swapped file is refused. Tested with GNOME Keyring and KWallet |
| 11 | An AI answer contains hidden links or images that leak the chat | Answers shown as text; formatting is cleaned; the window can't load anything from the internet | Built: answers become text, bold, code and headings, never links, pictures or HTML |
| 12 | A fake or altered download | Official sources, pinned versions, signature or checksum checked before anything runs; the user is told if neither exists | Built for the engines and the models: size and SHA-256 are part of the app. From llama.cpp's archives only the server and its libraries are kept, without the one for working over a network. It also gets OpenSSL from Ubuntu's archive, only so that it starts; without a network it never uses it. KoboldCpp can only unpack itself; it does so after the check, as Ollama's user, without a network and with one folder to write to |
| 13 | A harmful model file attacks the engine | Suggested models only from known publishers; engines run without admin rights, with limited file access and without internet | Built. llama.cpp and KoboldCpp run as Ollama's user, because the models belong to it, but everything is read-only for them, and they may not look into other programs. Before a model is loaded, our own code reads the start of its file and trusts no length in it. The user may also bring models from Ollama, Hugging Face or a file: the page warns and asks first, marks them "Not Checked by AIDirectio", and the gateway takes only a fingerprint, a plain name and known settings with them. A right fingerprint shows that a file is unchanged, not that its maker is honest |
| 14 | The app is tricked into running something as admin | One small helper with a fixed list of actions, no free-form commands, asked through the system's own prompt | Built: 16 actions, no settings except a folder and a plain name, both checked. A second program, `aidirectio-switch`, may be started without the password, but only by the user who sits at the computer and owns this AIDirectio, and it can only stop and start our services. A program of that user could do the same; it would gain nothing except an AI that is off. The three for Tailscale use the system's own package manager and a built-in key; they never change a Tailscale that the user installed. The advanced options of the engines never reach the admin part; gateway and runner accept only a fixed list, each within limits. One takes a path, the folder for models: system folders, home folders, links and odd letters are refused, and the admin's part only creates one folder there. Ollama's own user does the copying and deleting, so a swapped folder can't reach anything else; a link on the way there, even one put there at the last moment, is refused. In the packages, only the admin can change it, and the password is asked for every time |
| 15 | Too many requests freeze the computer | Limits on size, number and time, per device | Built for the gateway: 2 MB per question, two answers at a time, 8192 tokens each; leaving stops the model. Per device: one answer (a new question ends the one before) and 4 sign-ins; all devices together: 16 requests at the same time. Whatever they send, the gateway gets at most 1 GB of memory |
| 16 | Chats end up in logs | Logs never hold chat text, keys or addresses. Engine logging is checked too | All three engines and the gateway checked: a question appeared in no log and no file. What llama.cpp and KoboldCpp print is read for numbers about memory and dropped. After a crash no copy of an engine's memory is kept (`LimitCORE=0`) |
| 17 | A harmful update to AIDirectio itself | Signed packages; signing key kept off the build server; few dependencies, with locked versions; the user decides about each update | Built: once a day the app gets the signed list of its newest version from GitHub (AIDIter from the project's files, the desktop app from the latest release; neither takes the other's). The window checks the signature, and the helper checks list and package again on a copy only the admin can change, before the system's package manager gets it. Anything unsigned, changed, of the same version or older is refused, so taking over the GitHub account isn't enough. On Android the app checks the same list, then Android asks and accepts only the same signing key. What builds download is checked against fingerprints in the project |
| 18 | A router port opened for WireGuard is abused | Only with consent; WireGuard doesn't answer strangers; only the gateway is reachable through it | Step 7 |

## What we can't protect against
- Someone with admin rights on the home computer, or harmful software running as the owner. They can read chats while the app is in use.
- While a chat is open, its text is in the computer's memory, and Linux may move memory to the swap area on the disk. Full-disk encryption covers that too.
- Someone who can write to the disk could put back an older version of a chat or delete it. They can't read or change one.
- From outside one can see how many chats there are, roughly how long they are, and when they were last saved.
- An unlocked phone in someone else's hands, until its access is removed. If it may see saved chats, that person can read and delete all of them.
- While an allowed device shows a chat, its text passes through the gateway's memory, and through Tailscale's program for the website. Neither keeps it.
- Tailscale knows device names, addresses and connection times, though not chats. If AIDirectio installs it, Tailscale's log isn't sent to its makers (`TS_NO_LOGS_NO_SUPPORT`).
- After signing in, this computer accepts nothing from the private network (`--shields-up`) until the owner opens the door in Devices. Then Tailscale has to accept connections, so a firewall rule of ours drops everything that arrives on `tailscale0`; the page itself is handed out by Tailscale's own program and never passes there. Tailscale can't start without the rule. An admin or a program that empties the whole firewall (`nft flush ruleset`) would remove it until Tailscale starts again.
- The names of the computer and of the network are on the public list of certificates, for good. The owner is told before.
- The phone's page comes from the gateway through Tailscale's program on this computer, which could read the chat there, as any admin program can. On the way nobody can.
- Pairing trusts what the owner compares: whoever photographs the QR code and is faster than the owner's phone shows up with a number that the owner's phone doesn't show.
- The website keeps its own files in the browser, so that it opens without a connection; never questions, answers or chats. The one program that runs beside the page for this (`worker.js`) comes from the gateway like the rest, and the browser takes no other.
- While the door is open, this computer's own list of names (`/etc/hosts`) has one line of ours with its name and address in the private network, so that its browser finds the page. Every program here can read that line. It goes when the door closes.
- The QR code under Access through Web holds only the address of the page. Whoever sees it still needs to be in the private network, and to be allowed.
- When a code is scanned inside the website, the picture is read on the device and not kept. The page may use the camera, but not the microphone or the location.
- While a saved chat is open, the tab remembers its random number (not its name or text), to open it again after a new start. It goes with the tab.
- The keys are in the phone's browser. They can't be copied out by a page, but clearing the browser's data deletes them, and somebody with the unlocked phone can use them until the device is removed.
- The connection check shows the home's internet address to api.ipify.org, as visiting any website does. It runs only after a click, and nothing is kept.
- With Cloudflare Tunnel, Cloudflare could read the traffic. That's why it's a last resort.
- A model from elsewhere can give wrong or harmful answers on purpose. It can't reach the internet or the user's files.
- Ollama sees the names the user looks up there, and Hugging Face the searches, together with the home's internet address. Nothing is sent before the user presses the button.
- Ollama looks after all models and can change them. A model from elsewhere that takes over Ollama through a mistake in it could change the other models and read later chats. It still couldn't send them anywhere. Installing the models anew helps.
- GitHub sees the internet address of each computer and phone that looks for a new version, once a day. It can be switched off. Whoever controls the GitHub account can hide a new version, but can't bring in another one.
- Whoever has the owner's signing key and its passphrase can sign a harmful update.
- Checks find common problems. A clean result is not proof.

## Quantum computers
The owner decided on 30 December 2026: use quantum-safe protection wherever it exists. A big enough quantum computer could break today's usual key exchanges (such as X25519) and signatures (such as Ed25519). The urgent danger is someone recording traffic now and opening it later. Encryption with 256-bit keys and SHA-256 fingerprints are considered safe.

| Where | Protection | Status |
|---|---|---|
| Downloading models | TLS 1.3 with X25519 and ML-KEM-768 together, offered first. The model server uses it | Built and tested |
| Downloading an engine | The same offer, but `github.com` didn't accept it on 30 December 2026, so its first answer uses an ordinary key exchange; the file server behind it does accept it. The file is public, and its SHA-256 is built in | As far as GitHub allows |
| Whether a download is genuine | SHA-256 | Built |
| Between app, gateway and engines | Never leaves the computer, so there is nothing to record | Built |
| Chats on disk | Encryption with a random 256-bit key (XChaCha20-Poly1305) | Built. How well the key is protected in the password store depends on the system and the login password |
| Phone to home, through Tailscale | Tailscale 1.106 and later adds ML-KEM-768 when both sides have it. Require that version, and read `tailscale status --json` (`wg-v1-ts-pqh-v1`) to show whether it is really in use | Shown for each device (`LastProtocol`, from 1.106.5); older versions get a hint to update. Requiring it: step 5, with pairing |
| Phone to home, inside the private network | Our own TLS 1.3 that accepts only X25519 with ML-KEM-768, so it doesn't depend on Tailscale. Check that Android and its browsers support it | For the website: Tailscale's own TLS, which offers X25519 with ML-KEM-768; browsers choose it if they can, and we can't insist. The Android app insists: it accepts nothing else, and it calls only computers that Tailscale lists in the private network. Our own certificate comes later |
| Phone to home, through WireGuard | WireGuard itself isn't quantum-safe. Add a random 256-bit preshared key per device, handed over by QR code at home | Step 7 |
| Device keys and update signatures | A forged signature needs a quantum computer at that moment; recordings don't help. Use ML-DSA beside the ordinary signature where Android's secure hardware and our tools allow it | Built for the website: beside the ordinary signature (ECDSA P-256), each sign-in needs a second key made from the 256-bit secret in the QR code (HMAC-SHA256), which a quantum computer can't forge. A device added by typing has 140 bits instead: far too many to guess, also for a quantum computer, but fewer than with the QR code. ML-DSA: steps 6 and 8 |

Always both together, new and ordinary: the new methods are young, and this way both have to fail. Never write "quantum-proof" on a screen. Say what is used and only if it was measured.

## Decisions for step 2 (made by the owner, 30 December 2026)
**A. Closing Ollama off from other programs on the same computer.** It has no login, so it runs as its own system user, and only the gateway's user can reach it. Setup asks for the admin password once. **Built.**

The first idea was a firewall rule. What was built is stricter and leaves the firewall alone: Ollama has a network of its own with nothing in it, so it can't reach the internet or the home network, and nothing can connect to it. The one way in is `/run/aidirectio/ollama.sock`, a file that only the user `aidirectio` (and the admin) may open. llama.cpp and KoboldCpp got the same: each has a network of its own and one socket file.

**B. After a power cut, remote chat waits until the owner logs in.** The system's password store, which holds the chat encryption key, opens only then. Unlocking with the computer's security chip (TPM) may be offered later.
