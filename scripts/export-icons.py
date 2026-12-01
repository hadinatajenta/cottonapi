#!/usr/bin/env python3
"""Generate CottonAPI app icons matching CottonData's squircle + cotton-boll style."""

import subprocess
import sys
import tempfile
from pathlib import Path
from PIL import Image

COTTONDATA_ICON = Path("/Users/erendt/code/cottondata/assets/AppIcon-1024.png")


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def diagonal_gradient_pixel(x: int, y: int, width: int, height: int) -> tuple[int, int, int]:
    # Bottom-left (#2B31C2) -> mid (#4F46E5) -> top-right (#8B5CF6)
    nx = x / (width - 1)
    ny = 1.0 - (y / (height - 1))
    t = max(0.0, min(1.0, 0.52 * nx + 0.48 * ny))

    c0 = (43.0, 49.0, 194.0)
    c1 = (79.0, 70.0, 229.0)
    c2 = (139.0, 92.0, 246.0)

    if t < 0.5:
        u = t * 2.0
        r = lerp(c0[0], c1[0], u)
        g = lerp(c0[1], c1[1], u)
        b = lerp(c0[2], c1[2], u)
    else:
        u = (t - 0.5) * 2.0
        r = lerp(c1[0], c2[0], u)
        g = lerp(c1[1], c2[1], u)
        b = lerp(c1[2], c2[2], u)
    return int(round(r)), int(round(g)), int(round(b))


def build_cottonapi_master(source_path: Path, out_path: Path) -> Image.Image:
    src = Image.open(source_path).convert("RGBA")
    width, height = src.size
    src_px = src.load()

    out = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    out_px = out.load()

    for y in range(height):
        for x in range(width):
            r, g, b, a = src_px[x, y]
            if a == 0:
                continue

            # Extract crisp white cotton boll matte from CottonData's red-orange gradient.
            # Background has low blue/min channel (<= ~50) while cotton boll is pure white (255).
            whiteness = min(r, g, b)
            fg_alpha = max(0.0, min(1.0, (whiteness - 54.0) / (248.0 - 54.0)))

            br, bg, bb = diagonal_gradient_pixel(x, y, width, height)
            fr = int(round(lerp(br, 255.0, fg_alpha)))
            fg = int(round(lerp(bg, 255.0, fg_alpha)))
            fb = int(round(lerp(bb, 255.0, fg_alpha)))
            out_px[x, y] = (fr, fg, fb, a)

    out.save(out_path, "PNG", optimize=True)
    return out


def main() -> None:
    root = Path(__file__).resolve().parent.parent
    assets = root / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    master = assets / "AppIcon-1024.png"

    if not COTTONDATA_ICON.exists():
        sys.exit(f"Missing reference CottonData icon: {COTTONDATA_ICON}")

    img = build_cottonapi_master(COTTONDATA_ICON, master)

    for sz in (128, 256, 512):
        resized = img.resize((sz, sz), Image.Resampling.LANCZOS)
        resized.save(assets / f"AppIcon-{sz}.png", "PNG", optimize=True)

    if sys.platform == "darwin":
        with tempfile.TemporaryDirectory() as tmp:
            iconset = Path(tmp) / "AppIcon.iconset"
            iconset.mkdir()
            for sz in (16, 32, 128, 256, 512):
                img.resize((sz, sz), Image.Resampling.LANCZOS).save(
                    iconset / f"icon_{sz}x{sz}.png"
                )
                img.resize((sz * 2, sz * 2), Image.Resampling.LANCZOS).save(
                    iconset / f"icon_{sz}x{sz}@2x.png"
                )
            subprocess.run(
                ["iconutil", "-c", "icns", str(iconset), "-o", str(assets / "AppIcon.icns")],
                check=True,
            )

    for name in ("AppIcon-1024.png", "AppIcon-512.png", "AppIcon-256.png", "AppIcon-128.png", "AppIcon.icns"):
        p = assets / name
        if p.exists():
            print(f"OK: {p} ({p.stat().st_size:,} bytes)")


if __name__ == "__main__":
    main()
