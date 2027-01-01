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

## Publish a version
AIDirectio and AIDIter, the Android app, are released apart from each other. Each has its own number, its own files and its own signed list. `release/sign.sh aidirectio` or `release/sign.sh aiditer` signs one of them.

- **AIDirectio:** upload everything in `target/release/aidirectio` to a release `v<version>`, as a draft first. Publish it as the latest one: the desktop app always looks at that.
- **AIDIter:** upload everything in `target/release/aiditer` to a release `aiditer-v<version>`, as a draft first. Publish it, but **never as the latest one**, or the desktop app finds no version of its own. Then copy `SHA256SUMS` and `SHA256SUMS.sig` into `release/aiditer` and commit them: this is where the app looks. In this order, since the list has to name a file that is there.

Either app may be older than the other. The gateway keeps answering what older apps ask. Where that is impossible, it answers 426, and AIDIter tells the user to update it. What the gateway doesn't know it answers with 404, and AIDIter then says that the computer at home needs the update.

## See what the computer check finds
This only reads, and needs no desktop libraries:

    cargo run -p aidirectio-hardware --example check

## Texts and languages
English texts stand in the code, wrapped in `t("…")`. The translations are in `app/src/languages`, one file for each
language, with the English text as the key. `es-419.json` (Latin America) holds only what differs from `es-ES.json`.
- **A new or changed text:** put it into every file. `npm test` names each one that is missing, left over, or has other
  `{placeholders}`.
- **A new language:** a new file, a line in `LANGUAGES` in `app/src/lib/language.svelte.ts`, and one in `FILES` in
  `app/src-tauri/src/language.rs`. The password question and the menu entry have their own lines in `packages`.
- **AIDIter** has its texts where Android wants them: `android/app/src/main/res/values` (English) and `values-…`. `values-es`
  is Spain, `values-b+es+419` what differs in Latin America, `values-pt` Portugal. A new language also needs a line in
  `Language.kt` and `res/xml/languages.xml`. The build's own tests name what is missing. AIDIter names buttons of the
  desktop app; `npm test` checks that they are called the same.
- **The website for devices** has its texts in `crates/gateway/site`, wrapped in `t("…")` as well, and its translations in
  `languages` there; `es-419.js` again holds only what differs. `npm test` looks at them too. A new language also needs its
  lines in `language.js` there, and in `SITE` in `crates/gateway/src/phones.rs`. What Apple's menus are called comes from
  Apple's own help pages in each language.
- Corrections by people who speak a language well are very welcome, above all for the texts about security.

## Parts made by others
Each build collects the licences of everything inside with `tools/notices.py`, and stops if one is unknown or doesn't go
together with GPL-3.0. They end up in the packages as `THIRD-PARTY.txt` and in AIDIter under System, Licenses. The website's
are in `crates/gateway/site/licenses.txt`, written by hand.

## Checks
    cargo test                              # everything except the desktop window
    cd app && npm run check && npm test     # the interface
    tests/vm/run.sh                         # the installed parts, in throwaway virtual machines; see the file
    tests/android/test.sh                   # the Android app, on a virtual phone; see the file
    tests/android/local.sh <small .gguf>    # models that run on the phone itself, on virtual phones; see the file
    tests/release.sh                        # signing, with throwaway keys
    tests/update.sh                         # from one version to the next, in clean systems; see the file
    tests/languages.sh                      # the packaged window in every language; see the file
    tests/web/test.sh                       # the website for devices, in three kinds of browsers and every language; see the file

## Where things are
| Folder | What it holds |
|---|---|
| `app` | The desktop window: Svelte for the screens, Rust (Tauri) for what they may ask of the system |
| `crates/gateway` | The only door to the engines, and the website for devices (`site`) |
| `crates/helper` | The only part with admin rights, with a fixed list of actions |
| `crates/chats` | The encrypted chats |
| `crates/hardware`, `connection`, `models`, `sources`, `download` | The computer check, the connection check, the list of models, and downloads that are checked |
| `android` | AIDIter, the Android app, in Kotlin, Tailscale inside it in Go (`link`), and the engine for models on the phone (`engine`, llama.cpp) |
| `packages`, `release`, `tests` | Building, signing and testing |

[Plan](PLAN.md) · [Threat model](THREAT_MODEL.md) · [Rules for the look](DESIGN.md)
