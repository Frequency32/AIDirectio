# Building and testing AIDirectio

For people who want to work on the code. To use the app, take a finished package from the [releases](https://github.com/Frequency32/AIDirectio/releases).

## Look at the design
This shows every screen in a web browser, with made-up data. You need Node.js 22 or newer.

    cd app
    npm ci
    npm run dev

Then open http://127.0.0.1:5173.

## Open it as a real desktop window
Install Rust 1.92 or newer and the libraries for your distro:

    # Fedora
    sudo dnf install gcc webkit2gtk4.1-devel openssl-devel gtk3-devel librsvg2-devel
    # Debian/Ubuntu
    sudo apt install build-essential libwebkit2gtk-4.1-dev libssl-dev libgtk-3-dev librsvg2-dev
    # Arch
    sudo pacman -S --needed base-devel webkit2gtk-4.1 openssl gtk3 librsvg

Then, in `app`: `npm run tauri dev`.

## Build the packages
Needs only podman. They end up in `target/packages`. `release/sign.sh` signs them, with keys that only the maker has.

    packages/build.sh

To publish a version, upload everything in `target/release` to one GitHub release: as a draft first, and publish it once all files are there. The apps look at the newest release, so each one needs the Android app too.

## See what the computer check finds
This only reads, and needs no desktop libraries:

    cargo run -p aidirectio-hardware --example check

## Checks
    cargo test                              # everything except the desktop window
    cd app && npm run check && npm test     # the interface
    tests/vm/run.sh                         # the installed parts, in throwaway virtual machines; see the file
    tests/android/test.sh                   # the Android app, on a virtual phone; see the file
    tests/release.sh                        # signing, with throwaway keys
    tests/update.sh                         # from one version to the next, in clean systems; see the file
    tests/web/test.sh                       # the website for devices, in three kinds of browsers; see the file

## Where things are
| Folder | What it holds |
|---|---|
| `app` | The desktop window: Svelte for the screens, Rust (Tauri) for what they may ask of the system |
| `crates/gateway` | The only door to the engines, and the website for devices (`site`) |
| `crates/helper` | The only part with admin rights, with a fixed list of actions |
| `crates/chats` | The encrypted chats |
| `crates/hardware`, `connection`, `models`, `sources`, `download` | The computer check, the connection check, the list of models, and downloads that are checked |
| `android` | The Android app in Kotlin, and Tailscale inside it in Go (`link`) |
| `packages`, `release`, `tests` | Building, signing and testing |

[Plan](PLAN.md) · [Threat model](THREAT_MODEL.md) · [Rules for the look](DESIGN.md)
