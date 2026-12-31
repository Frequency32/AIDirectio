# The computer at home for test.sh: a stand-in for Ollama, the real gateway in front of it, and a stand-in for the
# desktop app, which keeps the chats. That one is away while the file "nobody" exists.
import asyncio, json, os, socket, subprocess

RUN = "/run/aidirectio"

async def ollama(reader, writer):
    head = (await reader.readuntil(b"\r\n\r\n")).decode()
    sizes = [int(line.split(":")[1]) for line in head.split("\r\n") if line.lower().startswith("content-length")]
    body = b""
    if sizes:
        body = await reader.readexactly(sizes[0])
    elif "chunked" in head.lower():
        while size := int((await reader.readline()).strip(), 16):
            body += await reader.readexactly(size)
            await reader.readline()

    def say(kind, data):
        writer.write(f"HTTP/1.1 200 OK\r\nContent-Type: application/{kind}\r\nConnection: close\r\n".encode() + data)

    def whole(data):
        say("json", f"Content-Length: {len(data)}\r\n\r\n".encode() + data)

    path = head.split(" ")[1]
    if path == "/api/tags":
        whole(json.dumps({"models": [{"name": f"own-file/{name}:latest", "size": 7} for name in ("my-model", "other-model")]}).encode())
    elif path == "/api/ps":
        whole(b'{"models":[]}')
    elif path == "/api/chat":
        asked = json.loads(body)["messages"]
        say("x-ndjson", b"\r\n")
        long = asked[-1]["content"] == "long"
        text = ["word "] * 2000 if long else [f"I heard {len(asked)} messages.\n", "- a **bold** word\n", "```sh\necho hello\n```\n", "Done."]
        if asked[-1]["content"] == "html":  # what a page must never take for its own
            text = ["<img src=x onerror=alert(1)> <b>bold</b>\n", "```html\n<script>alert(2)</script>\n```\n", "Done."]
        try:
            for one in text:
                writer.write((json.dumps({"message": {"role": "assistant", "content": one}, "done": False}) + "\n").encode())
                await writer.drain()
                await asyncio.sleep(0.05)
            writer.write(b'{"message":{"content":""},"done":true,"done_reason":"stop","eval_count":5,"eval_duration":1000000}\n')
        except OSError:
            open(f"{RUN}/stopped", "w").close()
    else:
        whole(b"{}")
    try:
        await writer.drain()
    except OSError:
        pass
    writer.close()

async def main():
    os.makedirs("/tmp/state", exist_ok=True)
    await asyncio.start_unix_server(ollama, RUN + "/ollama.sock")
    doors = []
    for name in ("phone", "gateway"):
        door = socket.socket(socket.AF_UNIX)
        door.bind(f"{RUN}/{name}.sock")
        door.listen()
        doors.append(door)

    def hand_over():  # as systemd does it
        first, second = (os.dup2(os.dup(door.fileno()), 20 + number) for number, door in enumerate(doors))
        os.dup2(first, 3)
        os.dup2(second, 4)

    subprocess.Popen(["sh", "-c", "LISTEN_PID=$$ LISTEN_FDS=2 exec /gateway"], preexec_fn=hand_over, close_fds=False, env={**os.environ, "STATE_DIRECTORY": "/tmp/state"})
    desk = None
    while True:
        there = not os.path.exists(f"{RUN}/nobody")
        if there and desk is None:
            desk = subprocess.Popen(["/desk", f"{RUN}/chats"])
        elif desk and not there:
            desk.kill()
            desk.wait()
            desk = None
        await asyncio.sleep(0.2)

asyncio.run(main())
