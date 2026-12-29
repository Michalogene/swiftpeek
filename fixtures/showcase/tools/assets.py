"""Rendered frames -> the asset catalog of Evenfall: bloom-NNN (JPEG, color) and shape-NNN (PNG, alpha only).

python assets.py <frames dir> <stills dir> <Assets.xcassets>       (needs numpy and Pillow)
A frame that is also in the stills is kept at full size; the others are reduced to 860 px.
"""
import glob, json, os, sys
import numpy as np
from PIL import Image
from concurrent.futures import ProcessPoolExecutor

def box(c, r):
    for ax in (0, 1):
        p = np.pad(c, [(r + 1, r) if k == ax else (0, 0) for k in (0, 1)], mode="edge").astype(np.float64).cumsum(ax)
        n = c.shape[ax]
        c = (np.take(p, np.arange(2 * r + 1, n + 2 * r + 1), ax) - np.take(p, np.arange(n), ax)) / (2 * r + 1)
    return c.astype(np.float32)

def save(im, cat, name, ext, **kw):
    d = f"{cat}/{name}.imageset"
    os.makedirs(d, exist_ok=True)
    im.save(f"{d}/{name}.{ext}", optimize=True, **kw)
    with open(f"{d}/Contents.json", "w", newline="\n") as f:
        json.dump({"images": [{"filename": f"{name}.{ext}", "idiom": "universal"}], "info": {"author": "xcode", "version": 1}}, f, indent=2)
        f.write("\n")

def job(a):
    path, n, cat, q, side = a
    im = Image.open(path).convert("RGBA")
    if side:
        im = im.convert("RGBa").resize((side, side), Image.LANCZOS).convert("RGBA")
    px = np.asarray(im).astype(np.float32)
    al = px[..., 3:4] / 255
    # The colors of the edge continue under the transparent pixels: no halo, no ringing.
    out, w = px[..., :3] * al, al
    for r in (2, 6, 18, 60):
        L = [box(c, r) for c in (*np.moveaxis(px[..., :3] * al, -1, 0), al[..., 0])]
        bw = L[3][..., None]
        b = np.stack(L[:3], -1)
        out = np.where(w > 0.999, out, out + (1 - w) * b / np.maximum(bw, 1e-4) * np.minimum(bw * 50, 1))
        w = w + (1 - w) * np.minimum(bw * 50, 1)
    # A light grade: lifted lights, a little more color.
    out = 255 * (np.clip(out, 0, 255) / 255) ** 0.88
    grey = out.mean(-1, keepdims=True)
    out = grey + (out - grey) * 1.12
    rgb = Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), "RGB")
    save(rgb, cat, f"bloom-{n}", "jpg", quality=q, subsampling=0)
    # The stem fades out at the bottom.
    h = px.shape[0]
    y = np.clip((0.97 - np.arange(h) / h) / 0.17, 0, 1)
    fade = (y * y * (3 - 2 * y))[:, None]
    lev = np.clip(px[..., 3] * fade, 0, 255).round().astype(np.uint8)
    lev[lev < 3] = 0
    m = Image.fromarray(lev, "P")
    m.putpalette(bytes(768))
    save(m, cat, f"shape-{n}", "png", transparency=bytes(range(256)))

if __name__ == "__main__":
    frames, stills, cat = sys.argv[1:4]
    os.makedirs(cat, exist_ok=True)
    with open(cat + "/Contents.json", "w", newline="\n") as f:
        f.write('{\n  "info": {\n    "author": "xcode",\n    "version": 1\n  }\n}\n')
    jobs = []
    for f in sorted(glob.glob(frames + "/f*.png")):
        name = os.path.basename(f)
        still = f"{stills}/{name}"
        big = os.path.exists(still)
        jobs.append((still if big else f, name[1:4], cat, 93 if big else 86, 0 if big else 860))
    with ProcessPoolExecutor(4) as ex:
        list(ex.map(job, jobs))
