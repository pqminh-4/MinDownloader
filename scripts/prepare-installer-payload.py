"""
Prepares embedded binary payloads for installer-ui (Min Downloader GlassSetup.exe):
  1. Copies freshly built NSIS payload -> installer-ui/src-tauri/payload/min-downloader-nsis.exe
  2. Zips browser-extension/dist      -> installer-ui/src-tauri/payload/browser-extension.zip
  3. Syncs brand icons                -> installer-ui/src-tauri/icons/ & installer-ui/public/
"""

from __future__ import annotations

import json
import os
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUNDLE_DIR = ROOT / "src-tauri" / "target" / "release" / "bundle"
NSIS_DIR = BUNDLE_DIR / "nsis"
EXT_DIST = ROOT / "browser-extension" / "dist"
TAURI_ICONS = ROOT / "src-tauri" / "icons"
PAYLOAD_DIR = ROOT / "installer-ui" / "src-tauri" / "payload"
SETUP_ICONS = ROOT / "installer-ui" / "src-tauri" / "icons"
SETUP_PUBLIC = ROOT / "installer-ui" / "public"
SETUP_RELEASE_EXE = ROOT / "installer-ui" / "src-tauri" / "target" / "release" / "min-downloader-setup.exe"

REQUIRED_EXT_FILES = (
    "manifest.json",
    "background.js",
    "content.js",
    "popup.html",
    "popup.js",
)
REQUIRED_ICONS = (
    "32x32.png",
    "128x128.png",
    "128x128@2x.png",
    "icon.ico",
    "icon.png",
)


def read_project_metadata() -> tuple[str, str]:
    tauri_conf = json.loads(
        (ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")
    )
    version = str(tauri_conf.get("version", "1.0.0"))
    product_name = str(tauri_conf.get("productName", "Min Downloader"))

    # Verify version parity across workspace manifests
    checks = {
        "package.json": json.loads((ROOT / "package.json").read_text(encoding="utf-8")).get("version"),
        "browser-extension/public/manifest.json": json.loads(
            (ROOT / "browser-extension" / "public" / "manifest.json").read_text(encoding="utf-8")
        ).get("version"),
        "installer-ui/src-tauri/tauri.conf.json": json.loads(
            (ROOT / "installer-ui" / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")
        ).get("version"),
    }
    mismatches = {k: v for k, v in checks.items() if v != version}
    if mismatches:
        print(
            f"Warning: Version mismatch vs src-tauri/tauri.conf.json ({version}): {mismatches}",
            file=sys.stderr,
        )
    return product_name, version


def resolve_nsis_exe(product_name: str, version: str) -> Path:
    exact = NSIS_DIR / f"{product_name}_{version}_x64-setup.exe"
    if exact.exists():
        return exact
    candidates = sorted(
        NSIS_DIR.glob("*-setup.exe"),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    if not candidates:
        sys.exit(
            f"Error: No NSIS setup executable found in {NSIS_DIR}. Run `pnpm tauri build` first."
        )
    return candidates[0]


def stage_release() -> None:
    if not SETUP_RELEASE_EXE.exists():
        sys.exit(f"Error: Built installer missing at {SETUP_RELEASE_EXE}")
    product_name, version = read_project_metadata()
    BUNDLE_DIR.mkdir(parents=True, exist_ok=True)
    out_exe = BUNDLE_DIR / f"{product_name}_{version}_x64-GlassSetup.exe"
    shutil.copy2(SETUP_RELEASE_EXE, out_exe)
    print(f"Published GlassSetup release: {out_exe} ({out_exe.stat().st_size / (1024 * 1024):.2f} MiB)")


def main() -> None:
    if "--stage-release" in sys.argv:
        stage_release()
        return

    product_name, version = read_project_metadata()
    nsis_exe = resolve_nsis_exe(product_name, version)

    if not EXT_DIST.exists():
        sys.exit(f"Error: Browser extension dist missing at {EXT_DIST}. Run `pnpm run ext:build` first.")
    missing_ext = [f for f in REQUIRED_EXT_FILES if not (EXT_DIST / f).is_file()]
    if missing_ext:
        sys.exit(
            f"Error: Incomplete browser-extension/dist (missing: {', '.join(missing_ext)}). Run `pnpm run ext:build` first."
        )

    missing_icons = [f for f in REQUIRED_ICONS if not (TAURI_ICONS / f).is_file()]
    if missing_icons:
        sys.exit(
            f"Error: Missing required icons in {TAURI_ICONS}: {', '.join(missing_icons)}"
        )

    PAYLOAD_DIR.mkdir(parents=True, exist_ok=True)
    SETUP_ICONS.mkdir(parents=True, exist_ok=True)
    SETUP_PUBLIC.mkdir(parents=True, exist_ok=True)

    # 1. Copy NSIS payload atomically
    target_nsis = PAYLOAD_DIR / "min-downloader-nsis.exe"
    tmp_nsis = PAYLOAD_DIR / "min-downloader-nsis.exe.tmp"
    shutil.copy2(nsis_exe, tmp_nsis)
    os.replace(tmp_nsis, target_nsis)

    # 2. Zip browser-extension/dist atomically
    target_zip = PAYLOAD_DIR / "browser-extension.zip"
    tmp_zip = PAYLOAD_DIR / "browser-extension.zip.tmp"
    try:
        with zipfile.ZipFile(tmp_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            for file_path in sorted(EXT_DIST.rglob("*")):
                if file_path.is_file():
                    rel = file_path.relative_to(EXT_DIST)
                    zf.write(file_path, rel.as_posix())
        os.replace(tmp_zip, target_zip)
    finally:
        tmp_zip.unlink(missing_ok=True)

    # 3. Sync icons to installer-ui
    for icon_name in REQUIRED_ICONS:
        shutil.copy2(TAURI_ICONS / icon_name, SETUP_ICONS / icon_name)

    if (ROOT / "public" / "favicon.svg").exists():
        shutil.copy2(ROOT / "public" / "favicon.svg", SETUP_PUBLIC / "favicon.svg")

    print(f"Prepared NSIS payload:      {target_nsis} ({target_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")
    print(f"Prepared Extension archive: {target_zip} ({target_zip.stat().st_size / 1024:.1f} KiB)")
    print("Synced icons into installer-ui/src-tauri/icons/")


if __name__ == "__main__":
    main()
