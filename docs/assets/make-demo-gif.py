"""Regenerates docs/assets/swiftpeek-demo.gif (the README demo): drives `swiftpeek mcp --headless`
through acceptance scenario 1 and assembles the framed screenshots. Needs Python 3 + Pillow.
Usage: python docs/assets/make-demo-gif.py <abs path to swiftpeek.exe> <abs path to
fixtures/acceptance/01_two_screen_app/ContentView.swift> docs/assets/swiftpeek-demo.gif"""
import base64
import io
import json
import subprocess
import sys

from PIL import Image

exe, fixture, out = sys.argv[1], sys.argv[2], sys.argv[3]
p = subprocess.Popen([exe, "mcp", "--headless"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.DEVNULL, text=True, encoding="utf-8")
next_id = 0


def call(method, params):
    global next_id
    next_id += 1
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": next_id, "method": method, "params": params}) + "\n")
    p.stdin.flush()
    while True:
        line = p.stdout.readline()
        msg = json.loads(line)
        if msg.get("id") == next_id:
            return msg


def tool(name, **args):
    r = call("tools/call", {"name": name, "arguments": args})
    res = r.get("result", {})
    if res.get("isError"):
        raise SystemExit(f"{name} failed: {res}")
    return res


def shot(appearance="current"):
    res = tool("screenshot", frame=True, scale=1, appearance=appearance)
    imgs = [c for c in res["content"] if c.get("type") == "image"]
    return [Image.open(io.BytesIO(base64.b64decode(i["data"]))).convert("RGBA") for i in imgs]


call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "gif", "version": "1"}})
frames = []  # (image, duration ms)
tool("open_preview", path=fixture)
frames.append((shot()[0], 1400))
text = "Walk the dog"
for i in range(1, len(text) + 1, 3):
    tool("type_text", target={"id": "titleField"}, text=text[:i], replace=True)
    frames.append((shot()[0], 90))
tool("type_text", target={"id": "titleField"}, text=text, replace=True)
frames.append((shot()[0], 700))
tool("tap", target={"id": "addButton"})
frames.append((shot()[0], 1200))
tool("tap", target={"text": "Walk the dog"})
frames.append((shot()[0], 1200))
tool("tap", target={"id": "likeButton"})
frames.append((shot()[0], 500))
tool("tap", target={"id": "likeButton"})
frames.append((shot()[0], 600))
tool("tap", target={"id": "doneToggle"})
frames.append((shot()[0], 1200))
light, dark = shot("both")
frames.append((dark, 1600))
tool("navigate_back")
frames.append((shot("light")[0], 1600))
p.stdin.close()
p.wait(timeout=10)

# Downscale, flatten on white, shared palette.
w = 300
out_frames, durations = [], []
for img, ms in frames:
    h = round(img.height * w / img.width)
    small = img.resize((w, h), Image.LANCZOS)
    bg = Image.new("RGB", small.size, (255, 255, 255))
    bg.paste(small, mask=small.split()[3])
    out_frames.append(bg)
    durations.append(ms)
q = [f.quantize(colors=255, method=Image.MAXCOVERAGE, dither=Image.NONE) for f in out_frames]
q[0].save(out, save_all=True, append_images=q[1:], duration=durations, loop=0, optimize=True)
print(out, len(q), "frames")
