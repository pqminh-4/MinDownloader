"""
Min Downloader — Branded NSIS & WiX Installer Artwork Generator
Renders design/installer/*.svg via ImageMagick 7 and saves exact-spec
24-bit Windows BMPs + 7-layer Win32 uninstaller.ico via Pillow.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
DESIGN_DIR = ROOT / "design" / "installer"
OUT_DIR = ROOT / "src-tauri" / "installer" / "assets"


def render_svg_rgba(svg_path: Path, width: int, height: int) -> Image.Image:
    if not svg_path.is_file():
        raise FileNotFoundError(f"Required installer SVG missing: {svg_path}")
    tmp = OUT_DIR / f"{svg_path.stem}.tmp.png"
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    cmd = [
        "magick",
        "-background",
        "none",
        "-density",
        "288",
        str(svg_path),
        "-resize",
        f"{width * 2}x{height * 2}!",
        f"PNG32:{tmp}",
    ]
    try:
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0:
            raise RuntimeError(f"ImageMagick failed for {svg_path}: {res.stderr}")
        with Image.open(tmp) as im:
            return im.convert("RGBA").resize((width, height), Image.Resampling.LANCZOS)
    finally:
        tmp.unlink(missing_ok=True)


def save_bmp24(img: Image.Image, out_bmp: Path) -> None:
    out_bmp.parent.mkdir(parents=True, exist_ok=True)
    bg = Image.new("RGB", img.size, (6, 10, 23))
    bg.paste(img, (0, 0), img if img.mode == "RGBA" else None)
    bg.save(out_bmp, format="BMP")


def build_wix_dialog(sidebar_img: Image.Image) -> Image.Image:
    """WiX 493x312 dialog bitmap: 164px dark Obsidian Aurora left panel + crisp white right canvas."""
    canvas = Image.new("RGBA", (493, 312), (255, 255, 255, 255))
    left = sidebar_img.resize((164, 312), Image.Resampling.LANCZOS)
    canvas.paste(left, (0, 0))
    return canvas


def build_wix_banner(header_img: Image.Image) -> Image.Image:
    """WiX 493x58 top banner: crisp white left title zone + right 150x58 Obsidian Aurora badge + bottom aurora rule."""
    canvas = Image.new("RGBA", (493, 58), (255, 255, 255, 255))
    draw = ImageDraw.Draw(canvas)
    right = header_img.resize((150, 58), Image.Resampling.LANCZOS)
    canvas.paste(right, (493 - 150, 0))
    # Subtle Aurora bottom divider across white left zone
    for x in range(0, 493 - 150):
        t = x / max(1, 493 - 150)
        r = int(99 + (56 - 99) * t)
        g = int(102 + (189 - 102) * t)
        b = int(241 + (248 - 241) * t)
        draw.line([(x, 56), (x, 57)], fill=(r, g, b, 255))
    return canvas


def save_uninstaller_ico(svg_path: Path, out_ico: Path) -> None:
    base = render_svg_rgba(svg_path, 512, 512)
    sizes = [16, 24, 32, 48, 64, 128, 256]
    frames = [base.resize((s, s), Image.Resampling.LANCZOS) for s in sizes]
    frames[-1].save(
        out_ico,
        format="ICO",
        bitmap_format="bmp",
        append_images=frames[:-1],
    )


def main() -> None:
    if not shutil.which("magick"):
        sys.exit("Error: ImageMagick (magick) is required on PATH.")

    sidebar = render_svg_rgba(DESIGN_DIR / "nsis-sidebar.svg", 164, 314)
    header = render_svg_rgba(DESIGN_DIR / "nsis-header.svg", 150, 57)
    uninst_header = render_svg_rgba(DESIGN_DIR / "nsis-uninstaller-header.svg", 150, 57)

    save_bmp24(sidebar, OUT_DIR / "nsis-sidebar.bmp")
    save_bmp24(header, OUT_DIR / "nsis-header.bmp")
    save_bmp24(uninst_header, OUT_DIR / "nsis-uninstaller-header.bmp")

    wix_dialog = build_wix_dialog(sidebar)
    wix_banner = build_wix_banner(header)
    save_bmp24(wix_dialog, OUT_DIR / "wix-dialog.bmp")
    save_bmp24(wix_banner, OUT_DIR / "wix-banner.bmp")

    save_uninstaller_ico(DESIGN_DIR / "uninstaller-icon.svg", OUT_DIR / "uninstaller.ico")

    for pattern in ("*.bmp", "*.ico"):
        for p in sorted(OUT_DIR.glob(pattern)):
            with Image.open(p) as im:
                print(f"{p.name:30} {str(im.size):12} {im.mode:5} {p.stat().st_size:7} B")


if __name__ == "__main__":
    main()
