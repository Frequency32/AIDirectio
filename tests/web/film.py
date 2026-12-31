# Writes a film of one picture, the QR code of a text, for a camera that doesn't exist: film.py <file.y4m> <text>
import subprocess, sys

rows = subprocess.run(["qrencode", "-l", "M", "-m", "4", "-t", "ASCII", "-o", "-", sys.argv[2]], capture_output=True, text=True, check=True).stdout.splitlines()
rows = [[row[at : at + 2] == "##" for at in range(0, len(row), 2)] for row in rows if row]
wide, high = 640, 480
size = high * 3 // 4 // len(rows)
left, top = (wide - size * len(rows)) // 2, (high - size * len(rows)) // 2
light = bytearray([190]) * (wide * high)
for y in range(size * len(rows)):
    for x in range(size * len(rows)):
        light[(top + y) * wide + left + x] = 30 if rows[y // size][x // size] else 225
with open(sys.argv[1], "wb") as film:
    film.write(f"YUV4MPEG2 W{wide} H{high} F10:1 Ip A1:1 C420mpeg2\n".encode())
    for _ in range(5):
        film.write(b"FRAME\n" + light + bytes([128]) * (wide * high // 2))
