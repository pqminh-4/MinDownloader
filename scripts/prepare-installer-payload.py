"""
Prepares embedded binary payloads for installer-ui (Min Downloader GlassSetup.exe):
  1. Resolves workspace `target/` directory dynamically via `cargo metadata` (fixes C-14)
  2. Verifies strict version parity across all workspace manifests (Tauri, Rust crates, React, Extension, Setup)
  3. Copies freshly built exact-version Tauri NSIS payload -> installer-ui/src-tauri/payload/min-downloader-nsis.exe
  4. Zips browser-extension/dist                           -> installer-ui/src-tauri/payload/browser-extension.zip
  5. Syncs brand icons                                     -> installer-ui/src-tauri/icons/ & installer-ui/public/
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXT_DIST = ROOT / "browser-extension" / "dist"
TAURI_ICONS = ROOT / "src-tauri" / "icons"
PAYLOAD_DIR = ROOT / "installer-ui" / "src-tauri" / "payload"
SETUP_ICONS = ROOT / "installer-ui" / "src-tauri" / "icons"
SETUP_PUBLIC = ROOT / "installer-ui" / "public"
SETUP_RELEASE_EXE = ROOT / "installer-ui" / "src-tauri" / "target" / "release" / "min-downloader-setup.exe"

REQUIRED_EXT_FILES = (
    "manifest.json",
    "background.js",
    "alt-bypass.js",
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


def resolve_cargo_target_dir() -> Path:
    try:
        res = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=True,
        )
        return Path(json.loads(res.stdout)["target_directory"])
    except Exception:
        return ROOT / "target"


def bundle_dir() -> Path:
    t = resolve_cargo_target_dir() / "release" / "bundle"
    if t.exists():
        return t
    legacy = ROOT / "src-tauri" / "target" / "release" / "bundle"
    return legacy if legacy.exists() else t


def _read_cargo_pkg_version(path: Path) -> str | None:
    if not path.is_file():
        return None
    text = path.read_text(encoding="utf-8")
    in_pkg = False
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("["):
            in_pkg = s == "[package]"
            continue
        if in_pkg:
            m = re.match(r'^version\s*=\s*"([^"]+)"', s)
            if m:
                return m.group(1).strip()
    return None


def verify_version_parity(
    root: Path = ROOT,
    expected_tag: str | None = None,
) -> tuple[str, str]:
    tauri_conf = json.loads(
        (root / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")
    )
    version = str(tauri_conf.get("version", "")).strip()
    product_name = str(tauri_conf.get("productName", "Min Downloader")).strip()
    if not version:
        raise ValueError("Missing version in src-tauri/tauri.conf.json")

    if expected_tag is not None:
        clean_tag = expected_tag.strip().lstrip("v")
        if clean_tag != version:
            raise ValueError(
                f"Expected release tag ({expected_tag}) does not match workspace version ({version})"
            )

    checks = {
        "package.json": json.loads((root / "package.json").read_text(encoding="utf-8")).get("version"),
        "src-tauri/Cargo.toml": _read_cargo_pkg_version(root / "src-tauri" / "Cargo.toml"),
        "crates/min-core/Cargo.toml": _read_cargo_pkg_version(root / "crates" / "min-core" / "Cargo.toml"),
        "browser-extension/package.json": json.loads(
            (root / "browser-extension" / "package.json").read_text(encoding="utf-8")
        ).get("version"),
        "browser-extension/public/manifest.json": json.loads(
            (root / "browser-extension" / "public" / "manifest.json").read_text(encoding="utf-8")
        ).get("version"),
        "browser-extension/manifest.firefox.json": json.loads(
            (root / "browser-extension" / "manifest.firefox.json").read_text(encoding="utf-8")
        ).get("version"),
        "installer-ui/package.json": json.loads(
            (root / "installer-ui" / "package.json").read_text(encoding="utf-8")
        ).get("version"),
        "installer-ui/src-tauri/Cargo.toml": _read_cargo_pkg_version(
            root / "installer-ui" / "src-tauri" / "Cargo.toml"
        ),
        "installer-ui/src-tauri/tauri.conf.json": json.loads(
            (root / "installer-ui" / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")
        ).get("version"),
    }
    mismatches = {k: v for k, v in checks.items() if v != version}
    if mismatches:
        raise ValueError(
            f"Strict version parity check failed vs src-tauri/tauri.conf.json ({version}): {mismatches}"
        )
    return product_name, version


def read_project_metadata() -> tuple[str, str]:
    try:
        return verify_version_parity(ROOT)
    except ValueError as err:
        sys.exit(f"Error: {err}")


def resolve_exact_nsis_exe(nsis_dir: Path, product_name: str, version: str) -> Path:
    exact = nsis_dir / f"{product_name}_{version}_x64-setup.exe"
    if exact.is_file():
        return exact
    raise FileNotFoundError(
        f"Expected exact-version NSIS setup executable missing at {exact}. "
        "Build the Tauri v2 bundle first with `pnpm tauri build`."
    )


def resolve_nsis_exe(product_name: str, version: str) -> Path:
    try:
        return resolve_exact_nsis_exe(bundle_dir() / "nsis", product_name, version)
    except FileNotFoundError as err:
        sys.exit(f"Error: {err}")


def verify_extension_dist(dist_dir: Path, expected_version: str, label: str = "Chrome MV3") -> None:
    if not dist_dir.is_dir():
        raise ValueError(f"{label} dist missing at {dist_dir}. Run `pnpm run ext:build` first.")
    missing_ext = [f for f in REQUIRED_EXT_FILES if not (dist_dir / f).is_file()]
    if missing_ext:
        raise ValueError(
            f"Incomplete {label} dist at {dist_dir} (missing: {', '.join(missing_ext)})."
        )
    manifest = json.loads((dist_dir / "manifest.json").read_text(encoding="utf-8"))
    built_ver = str(manifest.get("version", "")).strip()
    if built_ver != expected_version:
        raise ValueError(
            f"Stale {label} dist version ({built_ver}) does not match expected ({expected_version})."
        )


def build_portable_zip(
    root: Path = ROOT,
    release_exe: Path | None = None,
    ext_dist: Path = EXT_DIST,
    out_dir: Path | None = None,
) -> Path:
    product_name, version = verify_version_parity(root)
    exe_path = release_exe
    if exe_path is None:
        candidate = resolve_cargo_target_dir() / "release" / "min-downloader.exe"
        if not candidate.is_file():
            legacy = root / "src-tauri" / "target" / "release" / "min-downloader.exe"
            candidate = legacy if legacy.is_file() else candidate
        exe_path = candidate
    if not exe_path.is_file():
        raise FileNotFoundError(
            f"Release executable missing at {exe_path}. Run `pnpm tauri build` first."
        )
    verify_extension_dist(ext_dist, version, "Chrome MV3")

    dest_dir = out_dir or (root / "dist-portable")
    dest_dir.mkdir(parents=True, exist_ok=True)
    out_zip = dest_dir / f"{product_name}_{version}_x64-Portable.zip"
    tmp_zip = dest_dir / f"{product_name}_{version}_x64-Portable.zip.tmp"
    try:
        with zipfile.ZipFile(
            tmp_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
        ) as zf:
            zf.write(exe_path, "min-downloader.exe")
            zf.writestr(
                "portable.flag",
                "Portable mode enabled: Min Downloader stores SQLite database, settings, and temp files next to this executable.\n",
            )
            for file_path in sorted(ext_dist.rglob("*")):
                if file_path.is_file():
                    rel = file_path.relative_to(ext_dist)
                    zf.write(file_path, f"browser-extension/{rel.as_posix()}")
        os.replace(tmp_zip, out_zip)
    finally:
        tmp_zip.unlink(missing_ok=True)

    print(
        f"Created Portable release: {out_zip} ({out_zip.stat().st_size / (1024 * 1024):.2f} MiB)"
    )
    return out_zip


def stage_release() -> None:
    if not SETUP_RELEASE_EXE.exists():
        sys.exit(f"Error: Built installer missing at {SETUP_RELEASE_EXE}")
    product_name, version = read_project_metadata()
    bdir = bundle_dir()
    bdir.mkdir(parents=True, exist_ok=True)
    out_exe = bdir / f"{product_name}_{version}_x64-GlassSetup.exe"
    shutil.copy2(SETUP_RELEASE_EXE, out_exe)
    print(f"Published GlassSetup release: {out_exe} ({out_exe.stat().st_size / (1024 * 1024):.2f} MiB)")


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Verify version parity and prepare Min Downloader Windows release payloads."
    )
    parser.add_argument(
        "--stage-release",
        action="store_true",
        help="Copy built GlassSetup executable into bundle output directory.",
    )
    parser.add_argument(
        "--verify-only",
        action="store_true",
        help="Only verify workspace version parity (and optional --expected-tag) then exit.",
    )
    parser.add_argument(
        "--expected-tag",
        type=str,
        default=None,
        help="Expected git release tag (e.g. v4.1.1) to cross-check against workspace manifests.",
    )
    parser.add_argument(
        "--build-portable",
        action="store_true",
        help="Package Portable ZIP (min-downloader.exe + portable.flag + browser-extension/).",
    )
    args = parser.parse_args()

    if args.verify_only:
        try:
            product_name, version = verify_version_parity(ROOT, expected_tag=args.expected_tag)
        except ValueError as err:
            sys.exit(f"Error: {err}")
        print(f"Verified workspace version parity: {product_name} v{version}")
        return

    if args.stage_release:
        stage_release()
        return

    if args.build_portable:
        try:
            build_portable_zip(ROOT)
        except (ValueError, FileNotFoundError) as err:
            sys.exit(f"Error: {err}")
        return

    product_name, version = read_project_metadata()
    nsis_exe = resolve_nsis_exe(product_name, version)

    try:
        verify_extension_dist(EXT_DIST, version, "Chrome MV3")
    except ValueError as err:
        sys.exit(f"Error: {err}")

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

    if (ROOT / "public" / "logo-192.png").exists():
        shutil.copy2(ROOT / "public" / "logo-192.png", SETUP_PUBLIC / "logo-192.png")

    print(f"Prepared NSIS payload:      {target_nsis} ({target_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")
    print(f"Prepared Extension archive: {target_zip} ({target_zip.stat().st_size / 1024:.1f} KiB)")
    print("Synced icons into installer-ui/src-tauri/icons/")


if __name__ == "__main__":
    main()
