# The look of AIDirectio

**Idea: a private residence at night.** The app is a house that only its owner's people enter. So its materials are emerald lacquer, brass fittings, and one lit door: the AI at home. New screens use these parts instead of inventing others.

## Colours
Desktop: `app/src/app.css`. Android: `android/app/src/main/kotlin/aiditer/aid/Theme.kt`. Screens never contain colour values of their own, except the menu and the marks, which are the same in both looks.

| What | Light | Dark | Used for |
|---|---|---|---|
| Page, card, raised | porcelain with a hint of green | almost black green | surfaces |
| Lacquer | emerald | emerald | the menu, shapes behind signs on the phone |
| Main action (`--act`) | lacquer with brass writing | brass with dark writing | the one main button, own messages, switches |
| Brass (`--brass`) | dark brass | pale brass | lines, icons, the chosen thing, focus, charts |
| Private | green | green | "this is private" and nothing else |
| Look | amber | amber | "look here", always with a sign or words |
| Exposed | red | red | exposed or destructive |

- Brass is decoration and never a message. Amber is clearly more orange than brass.
- Text needs a contrast of 4.5 to 1 on every surface it stands on, borders of fields 3 to 1. Calculate it for both looks when a colour changes.
- **Material You:** on Android 12 or newer, Material You under Appearance in the settings takes the scheme from the wallpaper. It is off at first. `Signs` in `Theme.kt` (green, amber) stays the same with every wallpaper.

## Letters
- **Titles:** Marcellus, like an engraved nameplate. It has one weight: never make it bold, and don't use it for text below about 20 pixels.
- **Everything else:** Hanken Grotesk on the desktop, the phone's own font on Android. Numbers that change have digits of equal width.
- Both fonts are bundled, with their licences in `app/public/licenses` and `android/app/src/main/assets/licenses`.

## The icons
AIDirectio's is a Gothic cathedral with a lit door and rose window, where the AI lives (the owner's wish; until 0.5.0 it was a villa with a dome). AIDIter's is a gate with a path that winds through it to the light: the way home. Same brass, same laurel, so they belong together; nothing else may look like either.

`python3 tools/icon.py` draws both and writes every file with them. After a change, make the desktop's PNG files too, in `app`:

    npx tauri icon public/icon.svg -o /tmp/icons           # icon.png, 128x128.png, 128x128@2x.png
    npx tauri icon src-tauri/icons/small.svg -o /tmp/small  # only 32x32.png, which has no wreath
    npx tauri icon ../crates/gateway/site/square.svg -p 180,192,512 -o /tmp/square  # the website's icon-….png

Android colours the layer `icon_mono` after the wallpaper, if the home screen has themed icons switched on. The path and the light are solid there, the gate is paler, so the path stands out in every colour.

## Shapes and motion
- **The cathedral** (`House.svelte`) on the desktop and the website, **the gate** (`Gate.kt`) in AIDIter. On empty screens and the start of the setup. Their light breathes only while an answer is awaited; then it means "your AI is getting ready".
- Desktop: cards with large round corners, buttons like pills, switches instead of boxes to tick. A new screen comes up part by part (`.arrive`), once, in under a second.
- Choosing one from a list on the desktop: `Select.svelte`, never the system's `<select>`, whose list has foreign colours and letters. The one under the pointer is on a brass wash, the chosen one has a brass tick. A long list stands in two columns. The website has the same look in a sheet (`pick` in `parts.js`), which also suits a thumb.
- Android: Material 3 Expressive. Its shapes, springy motion, loading sign and wavy progress are used as they are; what to do is at the bottom, near the thumb.
- **Incognito** has one sign, a hat with glasses, in all three apps. On the phone and the website a strip above the chat, in the colours turned around, says it all the time; on the desktop the title does. It is never green: it says that nothing is saved, not that something is safer.
- **Where the AI runs** always stands under the model's name in AIDIter: On This Phone, or At Home, with AIDirectio.
- Settings in AIDIter are a list of pages, one for each subject, each with a sign and a line that says what is set.
- Nothing moves without end, except while something is awaited. "Less motion" in the system switches all movement off.
- No blur behind glass: it is slow in the Linux window without a strong graphics card.

## The website for devices
- The same colours, letters and house as the desktop, in `crates/gateway/site/style.css`. When a colour in `app/src/app.css` changes, change it there too.
- On a small screen: the chats in a drawer, the model and New Chat at the top, one box for writing at the bottom. From 60rem on, the lacquered list stays beside the chat.
- Everything that can be pressed is at least 44 pixels big. Nothing goes under the notch, the home bar or the keyboard. Letters in fields are never smaller than 16 pixels, or an iPhone zooms in.
- One thought per screen while adding a device: the house, a title, a sentence, and what to do.
