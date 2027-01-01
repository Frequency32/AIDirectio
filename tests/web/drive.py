# One way to three browsers: Chromium through its DevTools, Firefox through Marionette, WebKit through WebDriver.
import asyncio, base64, json, time, urllib.error, urllib.request

WAIT = "const done = arguments[arguments.length - 1]; (async () => (%s))().then((one) => done([one]), (error) => done({ error: String(error) }));"

class Page:
    async def js(self, code):
        """What the code gives, which may be a promise."""
        answer = await self.run(code)
        if isinstance(answer, dict):
            raise RuntimeError(f"{code[:120]}: {answer['error']}")
        return answer[0]

    async def wait(self, code, seconds=10):
        end = time.time() + seconds
        while time.time() < end:
            try:
                if await self.js(code):
                    return True
            except RuntimeError:  # the page is just being loaded
                pass
            await asyncio.sleep(0.05)
        return False

    async def sees(self, text, seconds=10):
        return await self.wait(f"document.body.innerText.includes({json.dumps(text)})", seconds)

    async def press(self, name, inside="document"):
        """Presses a button by its name, once it is there."""
        find = f"[...{inside}.querySelectorAll('button, a')].filter((one) => one.checkVisibility()).find((one) => (one.ariaLabel || one.innerText).trim() === {json.dumps(name)})"
        if not await self.wait(f"Boolean({find})"):
            raise RuntimeError(f"no button {name}: {await self.text()}")
        await self.js(f"{find}.click()")

    async def write(self, where, text):
        await self.js(f"(() => {{ const one = document.querySelector({json.dumps(where)}); one.focus(); one.value = {json.dumps(text)}; one.dispatchEvent(new Event('input', {{ bubbles: true }})); }})()")

    async def text(self):
        return await self.js("document.body.innerText")

    async def picture(self, name):
        await asyncio.sleep(0.6)  # until everything has arrived
        open(f"/shots/{name}.png", "wb").write(base64.b64decode(await self.photo()))

class Chromium(Page):
    @classmethod
    async def start(cls):
        import websockets
        for _ in range(200):
            try:
                cls.address = json.load(urllib.request.urlopen("http://127.0.0.1:9222/json/version"))["webSocketDebuggerUrl"]
                break
            except OSError:
                await asyncio.sleep(0.1)
        cls.connect = staticmethod(lambda to: websockets.connect(to, max_size=None))
        cls.browser = await cls.at(cls.address)
        return await cls.tab()

    @classmethod
    async def at(cls, address):
        self = cls()
        self.line, self.number, self.log = await cls.connect(address), 0, []
        return self

    @classmethod
    async def tab(cls, apart=False):
        """A tab, if wanted in a browser of its own that shares nothing with the others."""
        room = {"browserContextId": (await cls.browser.do("Target.createBrowserContext"))["browserContextId"]} if apart else {}
        made = (await cls.browser.do("Target.createTarget", url="about:blank", **room))["targetId"]
        self = await cls.at(cls.address.split("/devtools")[0] + "/devtools/page/" + made)
        for part in ("Page", "Runtime", "Log"):
            await self.do(part + ".enable")
        return self

    async def do(self, method, **about):
        self.number += 1
        await self.line.send(json.dumps({"id": self.number, "method": method, "params": about}))
        while True:
            answer = json.loads(await self.line.recv())
            if answer.get("id") == self.number:
                return answer.get("result", answer)
            if answer.get("method") in ("Runtime.exceptionThrown", "Log.entryAdded"):
                self.log.append(json.dumps(answer["params"])[:400])

    async def run(self, code):
        answer = await self.do("Runtime.evaluate", expression=f"(async () => (\n{code}\n))()", awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in answer or "result" not in answer:
            return {"error": json.dumps(answer)[:400]}
        return [answer["result"].get("value")]

    async def go(self, address):
        await self.do("Page.navigate", url=address)

    async def again(self):
        await self.do("Page.reload")

    async def photo(self):
        return (await self.do("Page.captureScreenshot"))["data"]

    async def size(self, wide, high, scale=1, touch=False):
        await self.do("Emulation.setDeviceMetricsOverride", width=wide, height=high, deviceScaleFactor=scale, mobile=touch)
        await self.do("Emulation.setTouchEmulationEnabled", enabled=touch, maxTouchPoints=5)

class Firefox(Page):
    @classmethod
    async def start(cls):
        self = cls()
        for _ in range(300):
            try:
                self.reader, self.writer = await asyncio.open_connection("127.0.0.1", 2828, limit=1 << 26)
                break
            except OSError:
                await asyncio.sleep(0.1)
        await self.hear()
        self.number = 0
        await self.do("WebDriver:NewSession", capabilities={"alwaysMatch": {"acceptInsecureCerts": True}})
        await self.do("WebDriver:SetTimeouts", script=30000)
        return self

    async def hear(self):
        size = int((await self.reader.readuntil(b":"))[:-1])
        return json.loads(await self.reader.readexactly(size))

    async def do(self, method, **about):
        self.number += 1
        text = json.dumps([0, self.number, method, about]).encode()
        self.writer.write(str(len(text)).encode() + b":" + text)
        _, _, error, answer = await self.hear()
        return {"error": error["message"]} if error else answer.get("value", answer) if isinstance(answer, dict) else answer

    async def run(self, code):
        return await self.do("WebDriver:ExecuteAsyncScript", script=WAIT % code, args=[], newSandbox=False, sandbox=None)

    async def go(self, address):
        await self.do("WebDriver:Navigate", url=address)

    async def again(self):
        # Marionette's own command goes past the page's worker, unlike a person's.
        await self.run("setTimeout(() => location.reload(), 50)")
        await asyncio.sleep(0.4)

    async def photo(self):
        return await self.do("WebDriver:TakeScreenshot", full=False)

    async def size(self, wide, high):
        await self.do("WebDriver:SetWindowRect", width=wide, height=high)

class WebKit(Page):
    @classmethod
    async def start(cls):
        self = cls()
        self.at = ""
        for _ in range(200):
            try:
                await self.ask("GET", "/status")
                break
            except OSError:
                await asyncio.sleep(0.1)
        made = await self.ask("POST", "/session", {"capabilities": {"alwaysMatch": {"acceptInsecureCerts": True, "webkitgtk:browserOptions": {"binary": "/usr/libexec/webkit2gtk-4.1/MiniBrowser", "args": ["--automation"]}}}})
        if "sessionId" not in made:
            raise RuntimeError(made)
        self.at = "/session/" + made["sessionId"]
        await self.ask("POST", "/timeouts", {"script": 30000})
        return self

    async def ask(self, how, path, about=None):
        def call():
            asked = urllib.request.Request("http://127.0.0.1:4444" + self.at + path, None if about is None else json.dumps(about).encode(), {"content-type": "application/json"}, method=how)
            try:
                return json.load(urllib.request.urlopen(asked, timeout=60))["value"]
            except urllib.error.HTTPError as error:
                value = json.load(error)["value"]
                return {"error": f"{value.get('error')} {value.get('message')}"}
        return await asyncio.to_thread(call)

    async def run(self, code):
        return await self.ask("POST", "/execute/async", {"script": WAIT % code, "args": []})

    async def go(self, address):
        await self.ask("POST", "/url", {"url": address})

    async def again(self):
        await self.ask("POST", "/refresh", {})

    async def photo(self):
        return await self.ask("GET", "/screenshot")

    async def size(self, wide, high):
        await self.ask("POST", "/window/rect", {"width": wide, "height": high})

BROWSERS = {"chromium": Chromium, "languages": Chromium, "firefox": Firefox, "webkit": WebKit}
