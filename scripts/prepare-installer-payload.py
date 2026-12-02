"""
Prepares embedded binary payloads for installer-ui (Min Downloader GlassSetup.exe):
  1. Copies freshly built NSIS payload -> installer-ui/src-tauri/payload/min-downloader-nsis.exe
  2. Zips browser-extension/dist      -> installer-ui/src-tauri/payload/browser-extension.zip
  3. Syncs brand icons                -> installer-ui/src-tauri/icons/ & installer-ui/public/
"""

from __future__ import annotations

import json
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


def stage_release() -> None:
    if not SETUP_RELEASE_EXE.exists():
        sys.exit(f"Error: Built installer missing at {SETUP_RELEASE_EXE}")
    pkg = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    version = pkg.get("version", "1.0.0")
    BUNDLE_DIR.mkdir(parents=True, exist_ok=True)
    out_exe = BUNDLE_DIR / f"Min Downloader_{version}_x64-GlassSetup.exe"
    shutil.copy2(SETUP_RELEASE_EXE, out_exe)
    print(f"Published GlassSetup release: {out_exe} ({out_exe.stat().st_size / (1024 * 1024):.2f} MiB)")


def main() -> None:
    if "--stage-release" in sys.argv:
        stage_release()
        return
    nsis_candidates = sorted(NSIS_DIR.glob("*-setup.exe"))
    if not nsis_candidates:
        sys.exit(f"Error: No NSIS setup executable found in {NSIS_DIR}. Run `pnpm tauri build` first.")
    nsis_exe = nsis_candidates[-1]

    if not EXT_DIST.exists():
        sys.exit(f"Error: Browser extension dist missing at {EXT_DIST}. Run `pnpm run ext:build` first.")

    PAYLOAD_DIR.mkdir(parents=True, exist_ok=True)
    SETUP_ICONS.mkdir(parents=True, exist_ok=True)
    SETUP_PUBLIC.mkdir(parents=True, exist_ok=True)

    # 1. Copy NSIS payload
    target_nsis = PAYLOAD_DIR / "min-downloader-nsis.exe"
    shutil.copy2(nsis_exe, target_nsis)

    # 2. Zip browser-extension/dist cleanly
    target_zip = PAYLOAD_DIR / "browser-extension.zip"
    with zipfile.ZipFile(target_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for file_path in sorted(EXT_DIST.rglob("*")):
            if file_path.is_file():
                rel = file_path.relative_to(EXT_DIST)
                zf.write(file_path, rel.as_posix())

    # 3. Sync icons to installer-ui
    for icon_name in ("32x32.png", "128x128.png", "128x128@2x.png", "icon.ico", "icon.png"):
        src_icon = TAURI_ICONS / icon_name
        if src_icon.exists():
            shutil.copy2(src_icon, SETUP_ICONS / icon_name)

    if (ROOT / "public" / "favicon.svg").exists():
        shutil.copy2(ROOT / "public" / "favicon.svg", SETUP_PUBLIC / "favicon.svg")

    print(f"Prepared NSIS payload:      {target_nsis} ({target_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")
    print(f"Prepared Extension archive: {target_zip} ({target_zip.stat().st_size / 1024:.1f} KiB)")
    print("Synced icons into installer-ui/src-tauri/icons/")


if __name__ == "__main__":
    main()
