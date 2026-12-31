# TLS in front of the gateway's door for devices, as Tailscale does it. The files in /tmp/play change what it does:
# "away" makes the computer unreachable, "newer" pretends that the page has a new version.
import asyncio, os, ssl

def there(name):
    return os.path.exists(f"/tmp/play/{name}")

async def front(reader, writer):
    if there("away"):
        return writer.transport.abort()
    home_reader, home_writer = await asyncio.open_unix_connection("/run/aidirectio/phone.sock")

    async def pass_on(source, target, answer):
        try:
            while data := await source.read(1 << 20):
                if there("away"):
                    break
                if answer and there("newer"):  # of the same length, so that nothing else has to change
                    data = data.replace(b'CACHE = "site-', b'CACHE = "next-').replace(b"<title>AIDirectio<", b"<title>AIDirectiO<")
                target.write(data)
                await target.drain()
        except OSError:
            pass
        target.close()

    await asyncio.gather(pass_on(reader, home_writer, False), pass_on(home_reader, writer, True))

async def main():
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain("/tmp/cert.pem", "/tmp/key.pem")
    await (await asyncio.start_server(front, "127.0.0.1", 443, ssl=tls)).serve_forever()

asyncio.run(main())
