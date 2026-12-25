"""
Prepares embedded binary payloads for Pure Rust GPUI MinSetup (`crates/mindownloader-setup`):
  1. Verifies strict version parity across ALL workspace crates, browser-extension manifests,
     NSIS script, package.json, and CHANGELOG.md (plus optional `--expect-tag vX.Y.Z` check).
  2. Fails fast if the exact `Min Downloader_<version>_x64-setup.exe` is missing (NO stale fallback!).
  3. Copies freshly built NSIS payload -> `crates/mindownloader-setup/payload/min-downloader-nsis.exe`
  4. Zips `browser-extension/dist`     -> `crates/mindownloader-setup/payload/browser-extension.zip`
  5. Stages built `MinDownloaderSetup.exe` -> `<target_dir>/release/bundle/Min Downloader_<ver>_x64-MinSetup.exe`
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
EXT_DIST_FIREFOX = ROOT / "browser-extension" / "dist-firefox"
CANONICAL_ICONS = ROOT / "assets" / "icons"
PAYLOAD_DIR = ROOT / "crates" / "mindownloader-setup" / "payload"
PRODUCT_NAME = "Min Downloader"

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


def resolve_cargo_target_dir(root: Path = ROOT) -> Path:
    try:
        res = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=root,
            capture_output=True,
            text=True,
            check=True,
        )
        return Path(json.loads(res.stdout)["target_directory"])
    except Exception:
        return root / "target"


def bundle_dir(root: Path = ROOT) -> Path:
    return resolve_cargo_target_dir(root) / "release" / "bundle"


def read_cargo_version(path: Path) -> str | None:
    if not path.is_file():
        return None
    m = re.search(r'^version\s*=\s*"([^"]+)"', path.read_text(encoding="utf-8"), re.MULTILINE)
    return m.group(1).strip() if m else None


def read_nsi_version(path: Path) -> str | None:
    if not path.is_file():
        return None
    m = re.search(r'!define\s+PRODUCT_VERSION\s+"([^"]+)"', path.read_text(encoding="utf-8"))
    return m.group(1).strip() if m else None


def changelog_has_version(path: Path, version: str) -> bool:
    if not path.is_file():
        return False
    clean = re.escape(version.strip().lstrip("v"))
    return bool(re.search(rf"^##\s+\[?v?{clean}\]?\b", path.read_text(encoding="utf-8"), re.MULTILINE))


def collect_version_parity(root: Path = ROOT) -> tuple[str, dict[str, str | None]]:
    canonical = read_cargo_version(root / "crates" / "mindownloader-gpui" / "Cargo.toml")
    if not canonical:
        raise RuntimeError("Missing version in crates/mindownloader-gpui/Cargo.toml")

    checks: dict[str, str | None] = {
        "crates/min-core/Cargo.toml": read_cargo_version(root / "crates" / "min-core" / "Cargo.toml"),
        "crates/min-signer/Cargo.toml": read_cargo_version(root / "crates" / "min-signer" / "Cargo.toml"),
        "crates/mindownloader-setup/Cargo.toml": read_cargo_version(
            root / "crates" / "mindownloader-setup" / "Cargo.toml"
        ),
        "package.json": json.loads((root / "package.json").read_text(encoding="utf-8")).get("version"),
        "browser-extension/package.json": json.loads(
            (root / "browser-extension" / "package.json").read_text(encoding="utf-8")
        ).get("version"),
        "browser-extension/public/manifest.json": json.loads(
            (root / "browser-extension" / "public" / "manifest.json").read_text(encoding="utf-8")
        ).get("version"),
        "browser-extension/manifest.firefox.json": json.loads(
            (root / "browser-extension" / "manifest.firefox.json").read_text(encoding="utf-8")
        ).get("version"),
        "installer/mindownloader.nsi": read_nsi_version(root / "installer" / "mindownloader.nsi"),
    }
    return canonical, checks


def verify_version_parity(root: Path = ROOT, expected_tag: str | None = None) -> tuple[str, str]:
    version, checks = collect_version_parity(root)
    mismatches = {k: v for k, v in checks.items() if v != version}
    if mismatches:
        raise ValueError(
            f"Strict version parity check failed vs crates/mindownloader-gpui/Cargo.toml ({version}): {mismatches}"
        )
    if not changelog_has_version(root / "CHANGELOG.md", version):
        raise ValueError(f"CHANGELOG.md is missing an entry for version {version}")
    if expected_tag:
        clean_tag = expected_tag.strip().lstrip("v")
        if clean_tag != version:
            raise ValueError(f"Git tag '{expected_tag}' does not match workspace version '{version}'")
    return PRODUCT_NAME, version


def verify_extension_dist(dist_dir: Path, expected_version: str, label: str) -> None:
    if not dist_dir.is_dir():
        raise FileNotFoundError(
            f"{label} missing at {dist_dir}. Run `pnpm run ext:build:firefox` first."
        )
    missing_ext = [f for f in REQUIRED_EXT_FILES if not (dist_dir / f).is_file()]
    if missing_ext:
        raise ValueError(f"Incomplete {label} (missing: {', '.join(missing_ext)}).")
    manifest_ver = json.loads((dist_dir / "manifest.json").read_text(encoding="utf-8")).get("version")
    if manifest_ver != expected_version:
        raise ValueError(
            f"Stale {label} manifest version '{manifest_ver}' != expected '{expected_version}'. "
            "Run `pnpm run ext:build:firefox` first."
        )


def resolve_exact_nsis_exe(nsis_dir: Path, product_name: str, version: str) -> Path:
    exact = nsis_dir / f"{product_name}_{version}_x64-setup.exe"
    if not exact.is_file():
        raise FileNotFoundError(
            f"Exact NSIS setup executable missing: {exact}. "
            "Build it first with `python scripts/build-windows-release.py` (stale older installers are never reused)."
        )
    return exact


def stage_release() -> None:
    product_name, version = verify_version_parity()
    target_dir = resolve_cargo_target_dir()
    setup_release_exe = target_dir / "release" / "MinDownloaderSetup.exe"
    if not setup_release_exe.is_file():
        sys.exit(f"Error: Built Pure Rust GPUI MinDownloaderSetup missing at {setup_release_exe}")
    bdir = bundle_dir()
    bdir.mkdir(parents=True, exist_ok=True)
    out_exe = bdir / f"{product_name}_{version}_x64-MinSetup.exe"
    shutil.copy2(setup_release_exe, out_exe)
    print(f"Published Pure Rust GPUI MinSetup release: {out_exe} ({out_exe.stat().st_size / (1024 * 1024):.2f} MiB)")


def main() -> None:
    parser = argparse.ArgumentParser(description="Prepare payloads and verify strict version parity for GPUI MinSetup")
    parser.add_argument("--stage-release", action="store_true", help="Copy built MinDownloaderSetup.exe to release bundle")
    parser.add_argument("--check-parity", action="store_true", help="Only verify version parity across repo & CHANGELOG")
    parser.add_argument("--expect-tag", default=None, help="Verify version matches expected git tag (e.g. v4.0.0)")
    args = parser.parse_args()

    try:
        if args.check_parity:
            product_name, version = verify_version_parity(expected_tag=args.expect_tag)
            print(f"Version parity OK: {product_name} v{version} (all manifests + Cargo.toml + NSIS + CHANGELOG match)")
            return

        if args.stage_release:
            stage_release()
            return

        product_name, version = verify_version_parity(expected_tag=args.expect_tag)
        nsis_exe = resolve_exact_nsis_exe(bundle_dir() / "nsis", product_name, version)
        verify_extension_dist(EXT_DIST, version, "Chrome MV3 browser-extension/dist")
        verify_extension_dist(EXT_DIST_FIREFOX, version, "Firefox MV3 browser-extension/dist-firefox")
    except (ValueError, FileNotFoundError, RuntimeError) as err:
        sys.exit(f"Error: {err}")

    missing_icons = [f for f in REQUIRED_ICONS if not (CANONICAL_ICONS / f).is_file()]
    if missing_icons:
        sys.exit(f"Error: Missing canonical icons in {CANONICAL_ICONS}: {', '.join(missing_icons)}")

    PAYLOAD_DIR.mkdir(parents=True, exist_ok=True)

    target_nsis = PAYLOAD_DIR / "min-downloader-nsis.exe"
    tmp_nsis = PAYLOAD_DIR / "min-downloader-nsis.exe.tmp"
    shutil.copy2(nsis_exe, tmp_nsis)
    os.replace(tmp_nsis, target_nsis)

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

    print(f"Prepared NSIS payload:      {target_nsis} ({target_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")
    print(f"Prepared Extension archive: {target_zip} ({target_zip.stat().st_size / 1024:.1f} KiB)")


if __name__ == "__main__":
    main()
