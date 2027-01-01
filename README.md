# AIDirectio

**Your own AI, on your own computer, within reach from anywhere.**

AIDirectio sets up a private AI on a Linux computer and lets your own phone, tablet or laptop use it. Your chats stay at home, encrypted. There is no AIDirectio account, no cloud and no tracking.

![The desktop app, with made-up data](docs/images/desktop.png)

## What It Does
- **Sets everything up.** It checks your computer, suggests a model that suits it, and installs it. No terminal needed.
- **Three engines:** Ollama, llama.cpp and KoboldCpp, all without access to the internet or your files.
- **Private chats,** encrypted on your disk, with the key in your system's password store.
- **From anywhere:** through our Android app AIDIter, or a web app for iPhone, iPad and other computers. Only devices you allow get in, and nothing is opened on your router.
- **Nine languages:** English, German, French, Spanish (Spain and Latin America), Portuguese (Portugal and Brazil) and Chinese (simplified and traditional).

## What You Need
- Fedora, Debian, Ubuntu or Arch on a 64-bit Intel or AMD computer
- About 15 GB of free disk space
- Best with an NVIDIA graphics card. Without one it works too, but slower
- For use away from home: a free [Tailscale](https://tailscale.com) account

## Install
Download the file for your system from the [newest release](https://github.com/Frequency32/AIDirectio/releases/latest), then open a terminal in your Downloads folder:

| System | Command |
|---|---|
| Fedora | `sudo dnf install ./aidirectio-*.x86_64.rpm` |
| Debian, Ubuntu | `sudo apt install ./aidirectio_*_amd64.deb` |
| Arch | `sudo pacman -U aidirectio-*-x86_64.pkg.tar.zst` |

Open AIDirectio from your menu. It guides you from there.

For Android 11 or newer, there is a companion app, **AIDIter**. It uses your AI at home, or runs a small model on the phone itself, also without AIDirectio and without a connection. It has [releases of its own](https://github.com/Frequency32/AIDirectio/releases?q=AIDIter&expanded=true): install the newest `AIDIter-….apk`.

## Learn More
- **[The wiki](https://github.com/Frequency32/AIDirectio/wiki)** explains every screen, step by step, and helps when something doesn't work
- [How it protects you, and what it can't protect against](docs/THREAT_MODEL.md)
- [Building it yourself](docs/DEVELOPMENT.md)

AIDirectio is young, and nobody from outside has reviewed its security yet. Found a security problem? Please report it privately, under Security → Report a vulnerability.

License: [GPL-3.0](LICENSE)
