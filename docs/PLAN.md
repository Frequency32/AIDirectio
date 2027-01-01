# AIDirectio: private AI at home, reachable from anywhere

**What it is:** a Linux desktop app that installs and runs local AI, plus an Android app that connects to it securely.

## Decided
- **Home computer:** Linux only, on Arch, Fedora and Debian/Ubuntu. No Windows version.
- **Remote:** Android first; other devices use the website inside the private network.
- **People:** built for a family, but the first version is owner-only.
- **Code:** open source under GPL-3.0.
- **Hardware:** NVIDIA graphics cards with Intel processors first. AMD and Intel graphics come later.
- **Access:** Tailscale is the easy default. **Scope:** text chat first; images, voice and documents later.

## How it fits together
- **Home app** (Tauri: Rust with a web-style interface): setup wizard, chat, models and dashboard.
- **Gateway** (small background service): the only door to the AI. Ollama, llama.cpp and KoboldCpp listen only on the computer itself, because [Ollama's local API has no login and many exposed servers have been abused](https://labs.cloudsecurityalliance.org/research/csa-research-note-exposed-ollama-third-party-occupation-2026/).
- **Android app (AIDIter):** runs small models on the phone itself, or uses the AI at home: scan a QR code at home once, then chat from anywhere. The website looks the same and does the same, and can be installed as an app on iPhones, iPads and computers.
- **Accounts inside:** every chat and device belongs to a person from day one, so adding family later needs no rebuild.

## Linux support
- Native packages: `.deb` for Debian/Ubuntu, `.rpm` for Fedora, and a `PKGBUILD` for Arch. Not Flatpak, whose sandbox gets in the way of installing services.
- The wizard detects the distro, its firewall and SELinux (on Fedora), and adapts to them.
- **GPUs:** NVIDIA first, with the processor as fallback when there is no usable card.
- **Driver check:** finds the card, the driver in use (NVIDIA's or the open-source nouveau) and its version, and whether the chosen engine supports it.
- It also spots common faults: driver installed but not loaded, a restart needed after an update, Secure Boot blocking it, or a laptop card that is asleep.
- Each result is one plain sentence plus the distro's official fix. It never changes drivers by itself.

## What the user sees
- **Setup:** check the hardware → recommend an engine and a model that fits → install → test chat. Plain words, with an "Advanced" switch for the rest.
- **Engines:** Ollama is the default and looks after the models; llama.cpp and KoboldCpp can be added to it and use the same files. Choose, install, update and remove each one. They start and stop by themselves.
- **Dashboard:** GPU, video memory, temperature, power, CPU, RAM and disk; loaded models, tokens per second, queue, history, connected devices and clear alerts. Readings a GPU doesn't provide are marked "not available".

## Access from outside
- **Detection:** compare the router's internet address with the one seen from outside, and check IPv6 and double routers. If the router won't answer, say "not sure" rather than guess. Ask first, since the check contacts an outside server.
- **Default for everyone: Tailscale.** It works behind CGNAT, opens no router ports and encrypts end to end. The [free plan covers 6 users, for non-commercial use](https://tailscale.com/blog/pricing-v4).
- **With a public IP: WireGuard** is offered too. It needs no outside company, but does need one router port opened.
- **ZeroTier** comes later. **Cloudflare Tunnel** is a last resort with a warning: Cloudflare can technically read the traffic, and it needs a domain.
- **On the phone:** Tailscale is built into our app. No second app, no VPN, and only the app's own traffic goes through it. If that fails on real phones, the way back is the official Tailscale app.

## Security and privacy rules
- Never expose an AI engine directly, and never open a router port without explicit consent.
- Quantum-safe wherever it exists: key exchange with ML-KEM-768 beside the ordinary one, 256-bit encryption, SHA-256. The threat model lists each place and what isn't covered yet.
- Each device gets its own key, approved at home and removable in one click; keys live in the system's secure storage.
- Remote devices can chat only. Installing, deleting and settings stay on the home computer unless the owner allows more.
- No telemetry and no AIDirectio cloud or account. Chats stay at home, encrypted on disk, with a "delete everything" button.
- People in the family with their own Tailscale account: share only this one computer with them ([Tailscale's guide](https://tailscale.com/docs/features/sharing)) instead of handing over a login. Each device is still allowed at home by QR code. Try it with a second account before promising it.
- Family members' chats will be separate and hidden in the app. The plan will state honestly that whoever has admin rights on the computer could still get at them.
- Downloads come only from official sources and are verified by signature or published checksum; if neither exists, the user is told. Models that aren't on our list need a confirmation and stay marked. Admin rights only for the steps that need them.
- A "Security check" page tests for exposed ports, outdated engines and old devices.

## Build order
Steps 1 to 6 and 8 are done.
1. Project skeleton, written threat model, clickable design of the main screens.
2. Hardware and NVIDIA driver check, Ollama, gateway and owner chat on Fedora, then Debian/Ubuntu and Arch.
3. Dashboard.
4. llama.cpp and KoboldCpp.
5. Network detection, Tailscale (1.106 or later, for its quantum-safe key exchange), QR pairing and the remote website.
6. Android app, given out as a signed APK: first a test app with Tailscale built in, then pairing and chat, then chats saved at home and shared by both.
7. WireGuard, for homes with a public IP.
   Before step 8: a new look for the desktop and the Android app ([its rules](DESIGN.md)). WireGuard comes after step 8.
8. Security review, signed packages and updates (GitHub Releases is the source; the apps look once a day, and the user decides; the desktop app and AIDIter have releases of their own). **First release.**
9. Later: family members, AMD and Intel graphics, ZeroTier, Cloudflare, images, voice and documents. A security review from outside.

**Testing:** automated tests for each step, fake routers for CGNAT cases, simulated driver faults, clean virtual machines for each distro, and real use on a laptop with an RTX 4060.

