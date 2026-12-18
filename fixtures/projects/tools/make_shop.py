"""Generates the images of the Stage 14b fixtures (target discovery and target resources):

- fixtures/projects/Shop/Sources/ShopUI/Resources/banner.png and banner@2x.png (loose PNGs, the
  @2x one is a different color so a test can tell which scale was drawn);
- .../Resources/Photos/photo.jpg (loose baseline JPEG, 4:2:0) and .../Resources/sunset.jpg
  (loose progressive JPEG, 4:2:2);
- fixtures/projects/XcodeShop/XcodeShop/hero.jpg (grayscale JPEG of the Resources build phase);
- fixtures/projects/BrandApp/.../photo.imageset/photo.jpg (a CMYK JPEG in an image set, which
  Stage 14a could not decode).

The pictures are simple gradients and shapes drawn for SwiftPeek's tests; they are part of
SwiftPeek and share its license (MIT OR Apache-2.0). Run with Pillow, from the repository
root:

    python fixtures/projects/tools/make_shop.py

The output only depends on the Pillow version (no timestamps, no randomness); the committed
files are what the tests decode, so regenerating them is never needed.
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SHOP = ROOT / "Shop" / "Sources" / "ShopUI" / "Resources"


def gradient(w, h, a, b):
    img = Image.new("RGB", (w, h))
    px = img.load()
    for x in range(w):
        t = x / max(w - 1, 1)
        c = tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))
        for y in range(h):
            px[x, y] = c
    return img


def photo(w, h):
    img = gradient(w, h, (40, 90, 160), (230, 180, 90))
    d = ImageDraw.Draw(img)
    d.ellipse((w * 0.55, h * 0.15, w * 0.85, h * 0.55), fill=(250, 240, 200))
    d.polygon([(0, h), (w * 0.35, h * 0.45), (w * 0.7, h)], fill=(30, 70, 50))
    d.rectangle((w * 0.08, h * 0.1, w * 0.3, h * 0.3), outline=(255, 255, 255), width=2)
    return img


def save_png(img, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, format="PNG", optimize=False, compress_level=9)


def save_jpeg(img, path, **options):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, format="JPEG", quality=85, optimize=False, **options)


def main():
    save_png(gradient(120, 20, (255, 120, 60), (250, 200, 80)), SHOP / "banner.png")
    save_png(gradient(240, 40, (60, 120, 255), (80, 200, 250)), SHOP / "banner@2x.png")
    save_jpeg(photo(160, 120), SHOP / "Photos" / "photo.jpg", subsampling=2)
    save_jpeg(photo(160, 120).transpose(Image.Transpose.FLIP_LEFT_RIGHT), SHOP / "sunset.jpg",
              subsampling=1, progressive=True)
    save_jpeg(photo(320, 180).convert("L"), ROOT / "XcodeShop" / "XcodeShop" / "hero.jpg",
              subsampling=0)
    brand = (ROOT / "BrandApp" / "Sources" / "BrandApp" / "Resources" / "Assets.xcassets"
             / "photo.imageset" / "photo.jpg")
    save_jpeg(photo(60, 30).convert("CMYK"), brand)


if __name__ == "__main__":
    main()
