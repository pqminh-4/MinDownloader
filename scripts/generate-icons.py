"""
Min Downloader — Deterministic Multi-Resolution Icon Generator
Renders design/brand/min-logo-master.svg and min-logo-compact.svg via ImageMagick 7
and packages optically optimized PNGs and a 7-layer Windows .ico via Pillow.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
BRAND_DIR = ROOT / "design" / "brand"
TAURI_ICONS = ROOT / "src-tauri" / "icons"
EXT_ICONS = ROOT / "browser-extension" / "public" / "icons"
PUBLIC_DIR = ROOT / "public"

MASTER_SVG = BRAND_DIR / "min-logo-master.svg"
COMPACT_SVG = BRAND_DIR / "min-logo-compact.svg"


def render_svg_to_png(svg_path: Path, out_png: Path, size: int) -> Image.Image:
    if not svg_path.is_file():
        raise FileNotFoundError(f"Required SVG missing: {svg_path}")
    out_png.parent.mkdir(parents=True, exist_ok=True)
    # Render at 2x supersampling for crisp anti-aliased edges
    super_size = max(size * 2, 512) if size < 512 else size
    tmp_png = out_png.with_suffix(".tmp.png")
    cmd = [
        "magick",
        "-background",
        "none",
        "-density",
        "384",
        str(svg_path),
        "-resize",
        f"{super_size}x{super_size}!",
        f"PNG32:{tmp_png}",
    ]
    try:
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0:
            raise RuntimeError(f"ImageMagick failed on {svg_path}: {res.stderr}")

        with Image.open(tmp_png) as im:
            rgba = im.convert("RGBA")
            if rgba.size != (size, size):
                rgba = rgba.resize((size, size), Image.Resampling.LANCZOS)
            rgba.save(out_png, format="PNG", optimize=True)
            return rgba.copy()
    finally:
        tmp_png.unlink(missing_ok=True)


def save_multi_ico(out_ico: Path, compact_base: Image.Image, master_base: Image.Image, sizes: list[int]) -> None:
    out_ico.parent.mkdir(parents=True, exist_ok=True)
    frames: list[Image.Image] = []
    for s in sizes:
        src = compact_base if s <= 32 else master_base
        frames.append(src.resize((s, s), Image.Resampling.LANCZOS))

    # Write standard 32-bit BGRA BMP/DIB frames for 100% Win32 rc.exe, Explorer, Taskbar & NSIS compatibility
    frames[-1].save(
        out_ico,
        format="ICO",
        bitmap_format="bmp",
        append_images=frames[:-1],
    )


def build_contact_sheet(master_1024: Image.Image, compact_512: Image.Image, out_path: Path) -> None:
    """Create a dark + light side-by-side optical contact sheet for visual QA."""
    w, h = 1120, 520
    sheet = Image.new("RGBA", (w, h), (7, 11, 24, 255))
    draw = ImageDraw.Draw(sheet)

    # Top half: Obsidian Dark (#060A17), Bottom half: Mica Pearl Light (#EEF2FA)
    draw.rectangle([0, 0, w, h // 2], fill=(6, 10, 23, 255))
    draw.rectangle([0, h // 2, w, h], fill=(238, 242, 250, 255))
    draw.line([0, h // 2, w, h // 2], fill=(99, 102, 241, 120), width=2)

    preview_sizes = [200, 128, 64, 48, 32, 24, 16]
    for row_idx, base_y in enumerate([h // 4, (h * 3) // 4]):
        x = 46
        for sz in preview_sizes:
            src = compact_512 if sz <= 32 else master_1024
            im = src.resize((sz, sz), Image.Resampling.LANCZOS)
            y = base_y - sz // 2
            sheet.alpha_composite(im, (x, y))
            x += sz + 44

    out_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_path, format="PNG")


def main() -> None:
    if not shutil.which("magick"):
        sys.exit("Error: ImageMagick (magick) is required on PATH.")

    TAURI_ICONS.mkdir(parents=True, exist_ok=True)
    EXT_ICONS.mkdir(parents=True, exist_ok=True)
    PUBLIC_DIR.mkdir(parents=True, exist_ok=True)

    # 1. Master 1024x1024 & Compact 512x512 base rasters
    master_1024 = render_svg_to_png(MASTER_SVG, BRAND_DIR / "min-logo-1024.png", 1024)
    compact_512 = render_svg_to_png(COMPACT_SVG, BRAND_DIR / "min-logo-compact-512.png", 512)

    # 2. Tauri Desktop & System Tray Icons
    compact_512.resize((32, 32), Image.Resampling.LANCZOS).save(TAURI_ICONS / "32x32.png", optimize=True)
    compact_512.resize((32, 32), Image.Resampling.LANCZOS).save(TAURI_ICONS / "tray-icon.png", optimize=True)
    master_1024.resize((128, 128), Image.Resampling.LANCZOS).save(TAURI_ICONS / "128x128.png", optimize=True)
    master_1024.resize((256, 256), Image.Resampling.LANCZOS).save(TAURI_ICONS / "128x128@2x.png", optimize=True)
    master_1024.resize((512, 512), Image.Resampling.LANCZOS).save(TAURI_ICONS / "icon.png", optimize=True)

    # 7-layer Windows ICO (16, 24, 32 from compact; 48, 64, 128, 256 from master)
    save_multi_ico(
        TAURI_ICONS / "icon.ico",
        compact_512,
        master_1024,
        [16, 24, 32, 48, 64, 128, 256],
    )

    # 3. Public Web Favicon & App Touch Icon
    shutil.copyfile(COMPACT_SVG, PUBLIC_DIR / "favicon.svg")
    save_multi_ico(
        PUBLIC_DIR / "favicon.ico",
        compact_512,
        master_1024,
        [16, 32, 48],
    )
    master_1024.resize((192, 192), Image.Resampling.LANCZOS).save(PUBLIC_DIR / "logo-192.png", optimize=True)

    # 4. Chrome / Edge Extension Icons
    compact_512.resize((16, 16), Image.Resampling.LANCZOS).save(EXT_ICONS / "icon16.png", optimize=True)
    compact_512.resize((32, 32), Image.Resampling.LANCZOS).save(EXT_ICONS / "icon32.png", optimize=True)
    master_1024.resize((48, 48), Image.Resampling.LANCZOS).save(EXT_ICONS / "icon48.png", optimize=True)
    master_1024.resize((128, 128), Image.Resampling.LANCZOS).save(EXT_ICONS / "icon128.png", optimize=True)

    # 5. Optional QA contact sheet
    if len(sys.argv) > 1 and sys.argv[1] == "--contact-sheet" and len(sys.argv) > 2:
        build_contact_sheet(master_1024, compact_512, Path(sys.argv[2]))

    # Verify ICO layers
    with Image.open(TAURI_ICONS / "icon.ico") as ico_check:
        print("Generated src-tauri/icons/icon.ico sizes:", sorted(ico_check.info.get("sizes", [])))
    print("All Min Downloader icons generated successfully!")


if __name__ == "__main__":
    main()
