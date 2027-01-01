# The checks for test.sh: what a person does with the page, and what must never happen.
import asyncio, glob, json, os, re, subprocess, sys, time
from drive import BROWSERS, Chromium

HOME = "https://home.test/"
bad = 0

def check(what, fine, more=""):
    global bad
    bad += not fine
    print("  ok   " if fine else "  FAIL ", what, "" if fine else f"\n        {str(more)[:900]}", flush=True)

def owner(how, path, about=None):
    """What the desktop app asks the gateway."""
    data = [] if about is None else ["-d", json.dumps(about)]
    said = subprocess.run(["curl", "-s", "-X", how, "--unix-socket", "/run/aidirectio/gateway.sock", "-H", "content-type: application/json", "http://x" + path, *data], capture_output=True, text=True).stdout
    return json.loads(said) if said else None

def play(name, yes=True):
    if yes:
        open(f"/tmp/play/{name}", "w").close()
    elif os.path.exists(f"/tmp/play/{name}"):
        os.remove(f"/tmp/play/{name}")

NUMBER = "document.querySelector('p.code')?.innerText.replace(' ', '')"
READY = "Boolean(document.querySelector('.go[aria-label=Send], .go[title=Send]')) && !document.querySelector('.ready')"

async def allow(page):
    if not await page.wait(f"Boolean({NUMBER})"):
        return False
    number = await page.js(NUMBER)
    stage = owner("GET", "/pairing")
    if stage.get("number") != number:
        return False
    owner("PUT", "/pairing/" + number)
    return await page.wait("Boolean(document.querySelector('textarea'))")

async def say(page, text, whole=True):
    await page.write("textarea", text)
    await page.js("document.querySelector('.write').requestSubmit()")
    if whole:
        await page.wait("Boolean(document.querySelector('.go.stop'))", 3)
        return await page.wait(READY, 15)

async def everyone(page):
    """In every browser: adding with a typed code, chatting, saved chats, and the time without a connection."""
    await page.size(1200, 860)
    await page.go(HOME)
    check("an unknown device is told what to do", await page.sees("Add This Device"), await page.text())
    await page.picture("1-add")
    begun = owner("POST", "/pairing")
    await page.press("Type the Code")
    await page.write("[name=code]", "0123")
    await page.press("Continue")
    check("half a code is noticed", await page.sees("isn't the whole code"))
    await page.write("[name=code]", begun["code"].lower().replace("0", "o"))
    grouped = await page.js("document.querySelector('[name=code]').value")
    check("a typed code is shown in groups of four", re.fullmatch(r"(\w{4} ){6}\w{4}", grouped), grouped)
    await page.picture("2-typed")
    await page.press("Continue")
    check("both screens show the same number, and the chat opens once the owner allows it", await allow(page), await page.text())
    check("the page's own letters are used", await page.js("document.fonts.ready.then(() => document.fonts.check('16px \"Hanken Grotesk\"') && document.fonts.check('30px Marcellus') && [...document.fonts].every((one) => one.status === 'loaded'))"))

    check("without the owner's permission it says that nothing is saved", await page.sees("Chats aren't being saved"))
    check("and answers all the same", await say(page, "first words") and await page.sees("I heard 1 messages"), await page.text())
    device = owner("GET", "/devices")[0]["id"]
    owner("PUT", f"/devices/{device}/chats", True)
    await page.again()
    check("once allowed, the house greets without a warning", await page.sees("saved there, encrypted"), await page.text())
    await page.picture("3-empty")
    await say(page, "tell me about bread")
    answer = "[...document.querySelectorAll('.answer')].at(-1)"
    check("an answer has lists, bold words and code", await page.js(f"{answer}.innerText.includes('• a bold word') && {answer}.querySelector('strong').innerText === 'bold' && {answer}.querySelector('pre').innerText === 'echo hello'"), await page.text())
    await say(page, "html")
    check("what looks like a web page is only text", await page.js(f"{answer}.innerText.includes('<img src=x onerror=') && !{answer}.querySelector('img, b, script')"), await page.js(f"{answer}.innerHTML"))
    await page.picture("4-chat")
    check("the model sees the whole chat", await say(page, "and more") and await page.sees("I heard 5 messages"), await page.text())
    chats = "[...document.querySelectorAll('.list .name span')].map((one) => one.textContent).join('|')"
    check("the chat is in the list", await page.wait(f"{chats} === 'tell me about bread'"), await page.js(chats))
    await page.again()
    check("the same chat is there after a new start", await page.sees("I heard 5 messages"), await page.text())

    await page.press("New Chat")
    await say(page, "something about cheese")
    await page.wait(f"{chats}.includes('cheese')")
    await page.js("(() => { const one = document.querySelector('[type=search]'); one.value = 'bread'; one.dispatchEvent(new Event('input')); })()")
    check("the search finds words", await page.wait(f"{chats} === 'tell me about bread'"), await page.js(chats))
    await page.js("(() => { const one = document.querySelector('[type=search]'); one.value = ''; one.dispatchEvent(new Event('input')); })()")
    await page.wait(f"{chats}.includes('cheese')")
    await page.js("document.querySelector('.list [title=\"Change tell me about bread\"]').click()")
    await page.write(".sheet input", "Baking")
    await page.press("Save")
    check("a chat gets a new name", await page.wait(f"{chats}.includes('Baking')"), await page.js(chats))
    await page.js("document.querySelector('.list [title=\"Change Baking\"]').click()")
    await page.press("Delete…")
    await page.sees("Delete This Chat?")
    await page.press("Delete It")
    check("a chat is deleted after a question", await page.wait(f"{chats} === 'something about cheese'"), await page.js(chats))

    await say(page, "long", whole=False)
    await page.sees("word word")
    await page.press("Stop")
    check("an answer stops", await page.wait(READY, 5))
    for _ in range(40):
        if os.path.exists("/run/aidirectio/stopped"):
            break
        await asyncio.sleep(0.05)
    check("and so does the engine", os.path.exists("/run/aidirectio/stopped"))

    saved = lambda: len(glob.glob("/run/aidirectio/chats/*"))
    device, before = owner("GET", "/devices")[0]["id"], saved()
    await page.press("New Chat")
    await page.wait("Boolean(document.querySelector('.hide'))")
    await page.press("Incognito")
    check("Incognito says what it is", await page.sees("Just Between Us"), await page.text())
    await page.picture("4-incognito")
    fine = await say(page, "whisper") and await page.sees("I heard 1 messages") and await say(page, "hush") and await page.sees("I heard 3 messages")
    check("it answers, and keeps the chat in mind", fine, await page.text())
    check("but nothing is saved", saved() == before and "whisper" not in await page.js(chats), await page.js(chats))
    await page.picture("4-incognito-chat")
    owner("PUT", f"/devices/{device}/incognito", False)
    await say(page, "third")
    check("once the owner says no, it isn't answered", await page.sees("Open AIDirectio on Your Computer First"), await page.text())
    await page.press("New Chat")
    check("and no longer offered", await page.sees("doesn't allow Incognito") and not await page.js("Boolean(document.querySelector('.hide'))"), await page.text())
    open("/run/aidirectio/nobody", "w").close()
    await asyncio.sleep(1)
    await say(page, "loophole")
    check("then it chats only if the computer can save", await page.sees("Open AIDirectio on Your Computer First") and await page.js("document.querySelector('textarea').value === 'loophole'"), await page.text())
    os.remove("/run/aidirectio/nobody")
    await asyncio.sleep(1)
    fine = await say(page, "loophole") and await page.sees("I heard 1 messages")
    await asyncio.sleep(0.5)
    check("and goes on once it can", fine and saved() == before + 1, await page.text())
    owner("PUT", f"/devices/{device}/incognito", True)

    open("/run/aidirectio/nobody", "w").close()
    await asyncio.sleep(1)
    await page.press("New Chat")
    check("without the desktop app it says that nothing is saved", await page.sees("isn't open on your computer"), await page.text())
    check("and still chats", await say(page, "are you there") and await page.sees("I heard 1 messages"), await page.text())
    os.remove("/run/aidirectio/nobody")

    check("nobody can read the keys, not even the page", await page.js("""(async () => {
        const device = await new Promise((done) => { const asked = indexedDB.open('aidirectio', 1); asked.onsuccess = () => { const got = asked.result.transaction('keys').objectStore('keys').get('device'); got.onsuccess = () => { asked.result.close(); done(got.result); }; }; });
        let refused = 0;
        for (const [key, kind] of [[device.key, 'pkcs8'], [device.second, 'raw']]) try { await crypto.subtle.exportKey(kind, key); } catch { refused++; }
        return refused === 2 && document.cookie === '';
    })()"""))
    check("the page can't call anywhere else", await page.js("fetch('https://example.com/').then(() => false, () => true)"))
    kept = await page.js("""(async () => { await navigator.serviceWorker.ready; const all = []; for (const name of await caches.keys()) for (const one of await (await caches.open(name)).keys()) all.push(new URL(one.url).pathname); return all; })()""")
    check("the browser keeps the page's files and nothing else", "/" in kept and "/app.js" in kept and len(kept) == 27 and not [one for one in kept if "api" in one], kept)

    await page.again()
    await page.wait("Boolean(navigator.serviceWorker.controller && document.querySelector('textarea'))")
    play("away")
    await page.again()
    check("without a connection it opens and says what is wrong", await page.sees("Your Home Computer Isn't Answering", 25), await page.text())
    await page.picture("5-away")
    play("away", False)
    await page.press("Try Again")
    check("and comes back with one press", await page.wait("Boolean(document.querySelector('textarea'))", 15), await page.text())

    play("newer")
    await page.write("textarea", "half a thought")
    await page.js("navigator.serviceWorker.ready.then((one) => one.update()).then(() => true)")
    await page.wait("caches.keys().then((all) => all.length === 1 && all[0].startsWith('next-'))", 15)
    check("a new version waits while something is being written", await page.js("document.querySelector('textarea').value === 'half a thought' && document.title === 'AIDirectio'"))
    await page.write("textarea", "")
    await page.js("document.dispatchEvent(new Event('visibilitychange'))")
    check("and then takes over by itself", await page.wait("document.title === 'AIDirectiO' && Boolean(document.querySelector('textarea'))", 15), await page.js("document.title"))
    play("newer", False)

    await page.press("This Device")
    await page.press("Remove This Device…")
    await page.press("Remove It")
    check("a device can remove itself", await page.sees("Add This Device") and owner("GET", "/devices") == [], owner("GET", "/devices"))
    await page.again()
    check("and has forgotten its keys", await page.sees("Add This Device"), await page.text())
    left = " ".join(open(one, errors="ignore").read() for one in glob.glob("/tmp/state/*") + glob.glob("/run/aidirectio/chats/**/*", recursive=True) if os.path.isfile(one))
    check("no chat can be read on the home computer's disk", "cheese" not in left and "first words" not in left)

IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1"
ANDROID = "Mozilla/5.0 (Linux; Android 16; K) AppleWebKit/537.36 Chrome/145 Mobile Safari/537.36"

async def chromium(page):
    """What only Chromium lets us try: links with a code, a camera, other sizes, and whether it can be installed."""
    phone = await Chromium.tab(apart=True)
    await phone.size(390, 780, 2, True)
    await phone.do("Emulation.setUserAgentOverride", userAgent=ANDROID)
    secret = owner("POST", "/pairing")["secret"]
    await phone.go(HOME + "#p=" + secret)
    check("the code in a link shows the number", await phone.wait(f"Boolean({NUMBER})"), await phone.text())
    await phone.picture("phone-number")
    history = json.dumps([one["url"] for one in (await phone.do("Page.getNavigationHistory"))["entries"]])
    check("the code is gone from the address and the history", await phone.js("location.href") == HOME and secret not in history, history)
    check("the computer sees what kind of device it is", owner("GET", "/pairing").get("name") == "Android Phone", owner("GET", "/pairing"))
    other = await Chromium.tab(apart=True)
    await other.go(HOME + "#p=" + secret)
    check("a second device can't use the same code", await other.sees("Another Device Used This Code"), await other.text())
    check("goes on to the chat", await allow(phone))
    owner("PUT", f"/devices/{owner('GET', '/devices')[0]['id']}/chats", True)
    await phone.again()
    await phone.sees("What's on Your Mind?")

    camera = await Chromium.tab(apart=True)
    await camera.size(390, 780, 2, True)
    subprocess.run(["python3", "/web/film.py", "/tmp/film.y4m", "https://elsewhere.test/#p=" + "a" * 43], check=True)
    await camera.go(HOME)
    await camera.press("Scan the Code")
    check("the camera refuses another computer's code", await camera.sees("code of another computer", 15), await camera.text())
    await camera.picture("phone-camera")
    await camera.press("Back")
    subprocess.run(["python3", "/web/film.py", "/tmp/film.y4m", HOME + "#p=" + owner("POST", "/pairing")["secret"]], check=True)
    await camera.press("Scan the Code")
    check("and reads the right one", await allow(camera), await camera.text())

    apple = await Chromium.tab(apart=True)
    await apple.size(375, 667, 2, True)
    await apple.do("Emulation.setUserAgentOverride", userAgent=IPHONE)
    begun = owner("POST", "/pairing")
    await apple.go(HOME + "#p=" + begun["secret"])
    check("an iPhone is told to put it on the Home Screen first", await apple.sees("Choose Add to Home Screen"), await apple.text())
    check("and the code isn't used up by that", owner("GET", "/pairing").get("number") is None, owner("GET", "/pairing"))
    await apple.picture("iphone-first")
    await apple.press("Go On in Safari Instead")
    check("it can go on in the browser", await allow(apple), await apple.text())

    faults = await phone.do("Page.getInstallabilityErrors")
    check("the browser can install it as an app", faults.get("installabilityErrors") == [], faults)
    sheet = await phone.do("Page.getAppManifest")
    check("nothing is wrong with its description", sheet.get("errors") == [] and sheet.get("data"), sheet.get("errors"))

    await say(phone, "Hello")
    await say(phone, "html")
    wide = "document.documentElement.scrollWidth > innerWidth || [...document.querySelectorAll('.room, .bar, .write, .talk')].some((one) => one.checkVisibility() && (one.getBoundingClientRect().right > innerWidth + 1 || one.scrollWidth > one.clientWidth + 1))"
    small = """[...document.querySelectorAll('button, select, input')].filter((one) => one.checkVisibility()).map((one) => [one.ariaLabel || one.innerText || one.type, one.closest('label') ?? one]).map(([name, one]) => [name, one.getBoundingClientRect()]).filter(([, box]) => box.height < 43.5 || box.width < 43.5).map(([name, box]) => `${name} ${box.width}x${box.height}`)"""
    for name, size, look, letters in [("phone", (390, 780), "light", 16), ("phone-dark", (390, 780), "dark", 16), ("small-big-letters", (320, 640), "dark", 32), ("lying", (740, 340), "light", 16), ("desktop", (1280, 800), "light", 16), ("desktop-dark", (1280, 800), "dark", 16)]:
        await phone.size(*size, 1, size[0] < 1000)
        await phone.do("Emulation.setEmulatedMedia", features=[{"name": "prefers-color-scheme", "value": look}, {"name": "prefers-reduced-motion", "value": "reduce"}])
        await phone.do("Page.setFontSizes", fontSizes={"standard": letters})
        await asyncio.sleep(0.2)
        await phone.picture(name + "-chat")
        check(f"{name}: nothing sticks out", not await phone.js(wide))
        tiny = await phone.js(small)
        check(f"{name}: everything is big enough for a finger", not tiny, tiny)
        if size[0] < 960:
            await phone.press("Chats")
            await asyncio.sleep(0.2)
            await phone.picture(name + "-list")
            tiny = await phone.js(small)
            check(f"{name}: also in the list", not tiny, tiny)
            await phone.js("document.querySelector('.drawer').close()")
        await phone.press("New Chat")
        await phone.sees("What's on Your Mind?")
        await phone.picture(name + "-empty")
        await phone.js("document.querySelector('.name').click()")
        await phone.wait("Boolean(document.querySelector('.answer'))")

    await say(phone, "long", whole=False)
    await phone.sees("word word")
    began = time.time()
    for one in owner("GET", "/devices"):
        owner("DELETE", "/devices/" + one["id"])
    check("a device removed at home is told at once", await phone.sees("This Device Isn't Added", 5) and time.time() - began < 3, await phone.text())
    for tab in (page, phone, camera, apple):
        noise = [one for one in tab.log if not re.search(r"status of (401|403|409)|example\.com|net::ERR_|Failed to load resource", one)]
        check("no errors in the browser", not noise, noise)

LANGUAGES = {"en": "en-GB", "de": "de-AT", "es-ES": "es-ES", "es-419": "es-MX", "fr": "fr-CA", "pt-BR": "pt-BR", "pt-PT": "pt-PT", "zh-Hans": "zh-CN", "zh-Hant": "zh-TW"}
WIDE = "document.documentElement.scrollWidth > innerWidth || [...document.querySelectorAll('button, h1, h2, p, .room, .bar, .write, .talk, .side, .middle, .sheet, .choices')].filter((one) => one.checkVisibility() && !one.matches('.list *') && (one.getBoundingClientRect().right > innerWidth + 1 || (one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).display !== 'inline'))).map((one) => `${one.tagName} ${one.className} ${one.innerText.slice(0, 40)}`).join('; ')"
SMALL = """[...document.querySelectorAll('button')].filter((one) => one.checkVisibility()).map((one) => [one.ariaLabel || one.innerText, one.getBoundingClientRect()]).filter(([, box]) => box.height < 43.5 || box.width < 43.5).map(([name, box]) => `${name} ${box.width}x${box.height}`)"""

async def languages(page):
    """Every language: found by itself, picked by hand, and with room for its longer words."""
    async def fits(what, tab):
        wrong = await tab.js(WIDE)
        check(f"{what}: nothing sticks out", not wrong, wrong)
        tiny = await tab.js(SMALL)
        check(f"{what}: everything is big enough for a finger", not tiny, tiny)

    async def words(tab, language):
        """What the page has to say, by its English texts."""
        load = lambda name: f"import('/languages/{name}.js').then((one) => one.default)"
        return {} if language == "en" else {**(await tab.js(load("es-ES")) if language == "es-419" else {}), **await tab.js(load(language))}

    find = "[...document.querySelectorAll('.choices button')].find((one) => one.querySelector('[lang=\"%s\"]')).click()"
    async def begin(tab, language, tag):
        await tab.size(390, 780, 1, True)
        await tab.do("Emulation.setUserAgentOverride", userAgent=ANDROID, acceptLanguage=tag)
        await tab.go(HOME)
        await tab.wait("Boolean(document.querySelector('h1'))")
        said = await words(tab, language)
        t = lambda text: said.get(text, text)
        check(f"{tag} gets {language}", await tab.js("[document.querySelector('h1').innerText, document.documentElement.lang]") == [t("Add This Device"), language], await tab.text())
        await tab.picture(f"{language}-1-add")
        await fits(f"{language}, first page", tab)
        await tab.press(t("Type the Code"))
        await fits(f"{language}, typing", tab)
        await tab.do("Emulation.setUserAgentOverride", userAgent=IPHONE, acceptLanguage=tag)
        await tab.again()
        check(f"{language}: the way onto an iPhone's Home Screen, with its sign", await tab.sees(t("Put It on Your Home Screen First")) and await tab.js("Boolean(document.querySelector('.steps li .sign')) && !document.body.innerText.includes('{')"), await tab.text())
        await tab.picture(f"{language}-2-iphone")
        await fits(f"{language}, iPhone", tab)
        for wrong in [one for one in tab.log if "net::ERR_" not in one]:
            check("no errors in the browser", False, wrong)
    tabs = [await Chromium.tab(apart=True) for _ in LANGUAGES]
    await asyncio.gather(*[begin(tab, *one) for tab, one in zip(tabs, LANGUAGES.items())])

    await page.size(390, 780, 1, True)
    await page.do("Emulation.setUserAgentOverride", userAgent=ANDROID, acceptLanguage="it")
    await page.go(HOME)
    check("a language that isn't here gets English", await page.sees("Add This Device") and await page.js("document.documentElement.lang") == "en")
    await page.press("Language: English")
    names = await page.js("[...document.querySelectorAll('.choices [lang]')].map((one) => one.lang).filter(Boolean)")
    check("the list has all of them", names == list(LANGUAGES), names)
    await page.picture("list")
    await page.js(find % "de")
    check("a choice works at once, before the device is added", await page.sees("Dieses Gerät hinzufügen"), await page.text())
    await page.again()
    check("and is remembered", await page.sees("Dieses Gerät hinzufügen"), await page.text())

    await page.go(HOME + "#p=" + owner("POST", "/pairing")["secret"])
    check("the device is added in German", await page.sees("Vergleiche diese Zahl") and await allow(page), await page.text())
    device = owner("GET", "/devices")[0]
    check("and tells its name in German", device["name"] == "Android-Handy", device)
    owner("PUT", f"/devices/{device['id']}/chats", True)
    await page.again()
    await page.wait("Boolean(document.querySelector('.write textarea'))")
    ready = "Boolean(document.querySelector('.go:not(.stop)')) && !document.querySelector('.ready') && document.querySelectorAll('.answer').length === 1"
    await say(page, "tell me about bread", whole=False)
    check("it answers", await page.wait(ready, 15), await page.text())
    await page.js("document.querySelector('.bar .field').click()")
    await page.js("[...document.querySelectorAll('.choices button')].at(-1).click()")
    check("another model can be picked from our own list", await page.wait("document.querySelector('.bar .field').innerText === 'other-model' && !document.querySelector('.sheet')"), await page.text())
    await page.write("textarea", "half a thought")

    async def change(language, was):
        await page.js("document.querySelector('.bar .round').click()")
        await page.press(was.get("Language", "Language"))
        await page.js(find % language)
        return await page.wait(f"document.documentElement.lang === '{language}' && !document.querySelector('dialog[open]')", 5)
    was = await words(page, "de")
    for language in [*list(LANGUAGES)[2:], "en", "de"]:
        done = await change(language, was)
        was = await words(page, language)
        t = lambda text: was.get(text, text)
        kept = await page.js("[document.querySelectorAll('.answer').length, document.querySelector('textarea').value, document.querySelector('.bar .field').innerText, document.querySelector('.think').innerText]")
        check(f"{language}: the page changes, and the chat, the draft and the model stay", done and kept == [1, "half a thought", "other-model", t("Think First")], kept)
        for name, size, letters in [("phone", (390, 780), 16), ("small", (320, 640), 32), ("wide", (1100, 760), 16)]:
            await page.size(*size, 1, size[0] < 960)
            await page.do("Page.setFontSizes", fontSizes={"standard": letters})
            await asyncio.sleep(0.05)
            await fits(f"{language}, {name}", page)
            if name == "small" and language in ("de", "pt-PT"):
                await page.picture(f"{language}-5-small")
            if size[0] < 960:
                await page.js("document.querySelector('.bar .round').click()")
                await fits(f"{language}, {name}, list of chats", page)
                if name == "phone" or language in ("de", "pt-PT"):
                    await page.picture(f"{language}-3-chats-{name}")
                await page.js("document.querySelector('.drawer').close()")
            elif language in ("pt-PT", "zh-Hant"):
                await page.picture(f"{language}-4-wide")
            await page.press(t("This Device")) if name == "wide" else None
            if name == "wide":
                await fits(f"{language}, about the device", page)
                await page.js("document.querySelector('.sheet').close()")
        await page.size(390, 780, 1, True)
        await page.do("Page.setFontSizes", fontSizes={"standard": 16})

    await say(page, "long", whole=False)
    await page.sees("word word")
    await page.js("document.querySelector('.bar .round').click()")
    await page.press("Sprache")
    await page.js(find % "fr")
    check("while an answer is being written, it says that this has to wait", await page.sees("Gerade wird eine Antwort geschrieben") and await page.js("document.documentElement.lang") == "de", await page.text())
    await page.picture("wait")
    await page.js("document.querySelectorAll('dialog[open]').forEach((one) => one.close())")
    await page.press("Stopp") if await page.js("document.querySelector('.go').ariaLabel === 'Stopp'") else await page.js("document.querySelector('.go').click()")
    await page.wait("Boolean(document.querySelector('.go:not(.stop)'))")

    await page.wait("Boolean(navigator.serviceWorker.controller)")
    play("away")
    await page.again()
    check("without a connection it speaks the chosen language", await page.sees(was["Your Home Computer Isn't Answering"], 25), await page.text())
    await page.js("document.querySelector('.speak').click()")
    await page.js(find % "zh-Hant")
    check("and can change it even then", await page.sees((await words(page, "zh-Hant"))["Your Home Computer Isn't Answering"]), await page.text())
    await page.picture("away")
    play("away", False)
    noise = [one for one in page.log if not re.search(r"status of (401|403)|net::ERR_", one)]
    check("no errors in the browser", not noise, noise)

async def main():
    page = await BROWSERS[sys.argv[1]].start()
    for _ in range(100):
        if os.path.exists("/run/aidirectio/gateway.sock") and owner("GET", "/health"):
            break
        await asyncio.sleep(0.1)
    try:
        await (languages if sys.argv[1] == "languages" else everyone)(page)
        if sys.argv[1] == "chromium":
            await chromium(page)
    except Exception as error:
        check("the test itself", False, repr(error))
        await page.picture("broken")
    print("problems:", bad, flush=True)

asyncio.run(main())
sys.exit(bool(bad))
