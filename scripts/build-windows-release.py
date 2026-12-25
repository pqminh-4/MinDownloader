"""
Builds the official Min Downloader v4.0 Pure Rust Native GPUI release artifacts:
  1. Compiles `crates/mindownloader-gpui` (--release) -> `MinDownloader.exe`
  2. Runs headless `MinDownloader.exe --smoke-test`
  3. Bundles Chrome (`browser-extension/dist`) and Firefox (`browser-extension/dist-firefox`) MV3 builds into `<stage_dir>/`
  4. Packages Portable `.zip` with `portable.flag` -> `dist-portable/Min Downloader_<ver>_x64-Portable.zip`
  5. Compiles `installer/mindownloader.nsi` -> `<target_dir>/release/bundle/nsis/Min Downloader_<ver>_x64-setup.exe`
  6. Signs NSIS installer with Pure Rust `crates/min-signer` (Ed25519 Minisign compatible with v1.1.x, v2.x & v4.0+)
  7. Optionally builds Pure Rust GPUI `crates/mindownloader-setup` (`MinDownloaderSetup.exe`) with `--with-minsetup`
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
GPUI_CARGO = ROOT / "crates" / "mindownloader-gpui" / "Cargo.toml"
NSI_SCRIPT = ROOT / "installer" / "mindownloader.nsi"
CANONICAL_ICON = ROOT / "assets" / "icons" / "icon.ico"
EXT_DIST = ROOT / "browser-extension" / "dist"
EXT_DIST_FIREFOX = ROOT / "browser-extension" / "dist-firefox"
PORTABLE_DIR = ROOT / "dist-portable"


def cargo_target_dir() -> Path:
    res = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    meta = json.loads(res.stdout)
    return Path(meta["target_directory"])


def read_cargo_version(cargo_toml: Path) -> str:
    text = cargo_toml.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not m:
        raise ValueError(f"Could not find package version in {cargo_toml}")
    return m.group(1).strip()


def read_version() -> str:
    return read_cargo_version(GPUI_CARGO)


def find_makensis() -> str | None:
    found = shutil.which("makensis")
    if found:
        return found
    local_app = Path(os.environ.get("LOCALAPPDATA", ""))
    candidates = [
        Path(r"C:\Program Files (x86)\NSIS\makensis.exe"),
        Path(r"C:\Program Files\NSIS\makensis.exe"),
        local_app / "tauri" / "NSIS" / "makensis.exe",
    ]
    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)
    return None


def build_portable_zip(publish_dir: Path, version: str) -> Path:
    PORTABLE_DIR.mkdir(parents=True, exist_ok=True)
    out_zip = PORTABLE_DIR / f"Min Downloader_{version}_x64-Portable.zip"
    tmp_zip = out_zip.with_suffix(".zip.tmp")
    try:
        with zipfile.ZipFile(tmp_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            for file_path in sorted(publish_dir.rglob("*")):
                if file_path.is_file():
                    rel = file_path.relative_to(publish_dir)
                    zf.write(file_path, f"MinDownloader/{rel.as_posix()}")
            zf.writestr(
                "MinDownloader/portable.flag",
                "Portable mode enabled — SQLite database is stored in ./data/min_downloader.db\n",
            )
        os.replace(tmp_zip, out_zip)
    finally:
        tmp_zip.unlink(missing_ok=True)
    print(f"Built Portable ZIP: {out_zip} ({out_zip.stat().st_size / (1024 * 1024):.2f} MiB)")
    return out_zip


def maybe_authenticode_sign(exe_path: Path) -> None:
    pfx = os.environ.get("WINDOWS_CERT_PFX")
    if not pfx or not Path(pfx).is_file():
        return
    signtool = shutil.which("signtool")
    if not signtool:
        print("Warning: WINDOWS_CERT_PFX set but signtool.exe not found in PATH.", file=sys.stderr)
        return
    pwd = os.environ.get("WINDOWS_CERT_PASSWORD", "")
    cmd = [
        signtool,
        "sign",
        "/fd",
        "SHA256",
        "/tr",
        "http://timestamp.digicert.com",
        "/td",
        "SHA256",
        "/f",
        pfx,
    ]
    if pwd:
        cmd.extend(["/p", pwd])
    cmd.append(str(exe_path))
    subprocess.run(cmd, check=True)
    print(f"Authenticode signed: {exe_path.name}")


def maybe_ed25519_sign(nsis_exe: Path, version: str, target_dir: Path) -> None:
    key = os.environ.get("TAURI_SIGNING_PRIVATE_KEY")
    key_file: Path | None = None
    if key:
        try:
            if "\n" not in key and "\r" not in key and len(key) < 260 and Path(key).is_file():
                key_file = Path(key)
        except OSError:
            key_file = None
    else:
        default_key = Path.home() / ".tauri" / "min-downloader.key"
        if default_key.is_file():
            key_file = default_key

    if not key and not key_file:
        print("Note: TAURI_SIGNING_PRIVATE_KEY not set — skipping Ed25519 .sig generation.")
        return

    print("Building Pure Rust Ed25519 signer (crates/min-signer)...")
    subprocess.run(["cargo", "build", "-p", "min-signer", "--release"], cwd=ROOT, check=True)
    signer_exe = target_dir / "release" / ("min-signer.exe" if os.name == "nt" else "min-signer")
    if not signer_exe.is_file():
        sys.exit(f"Error: Compiled signer binary missing: {signer_exe}")

    env = os.environ.copy()
    env.setdefault("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")
    cmd = [str(signer_exe), "--app-version", version]
    if key_file is not None:
        cmd.extend(["-f", str(key_file)])
    cmd.append(str(nsis_exe))

    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    sig_file = Path(f"{nsis_exe}.sig")
    if sig_file.is_file():
        print(f"Ed25519 signed (Pure Rust min-signer): {sig_file} (bound to v{version})")


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Build Min Downloader v4.0 Pure Rust Native GPUI Release NSIS, MinSetup & Portable packages"
    )
    parser.add_argument("--portable-only", action="store_true", help="Only build Portable ZIP")
    parser.add_argument("--skip-publish", action="store_true", help="Reuse existing gpui-stage directory")
    parser.add_argument(
        "--with-glass-setup",
        "--with-minsetup",
        dest="with_glass_setup",
        action="store_true",
        help="Also build Pure Rust GPUI MinDownloaderSetup.exe",
    )
    args = parser.parse_args()

    version = read_version()
    target_dir = cargo_target_dir()
    publish_dir = target_dir / "release" / "gpui-stage"

    if not args.skip_publish:
        print("1/5 Building Pure Rust Native GPUI MinDownloader.exe (--release)...")
        subprocess.run(
            ["cargo", "build", "-p", "mindownloader-gpui", "--release"],
            cwd=ROOT,
            check=True,
        )

        gpui_exe = target_dir / "release" / "MinDownloader.exe"
        if not gpui_exe.is_file():
            sys.exit(f"Error: Missing compiled Pure Rust GPUI binary: {gpui_exe}")

        print("2/5 Running headless smoke-test & staging Pure Rust GPUI payload...")
        subprocess.run([str(gpui_exe), "--smoke-test"], cwd=ROOT, check=True)

        if publish_dir.exists():
            shutil.rmtree(publish_dir)
        publish_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(gpui_exe, publish_dir / "MinDownloader.exe")
    else:
        if not (publish_dir / "MinDownloader.exe").is_file():
            sys.exit(f"Error: Missing staged {publish_dir / 'MinDownloader.exe'}")

    for src_dir, dest_name, label in [
        (EXT_DIST, "browser-extension", "Chrome/Edge MV3"),
        (EXT_DIST_FIREFOX, "browser-extension-firefox", "Firefox MV3"),
    ]:
        manifest_path = src_dir / "manifest.json"
        if not manifest_path.is_file():
            sys.exit(
                f"Error: {label} build missing at {src_dir}. Run `pnpm run ext:build:firefox` first."
            )
        ext_ver = json.loads(manifest_path.read_text(encoding="utf-8")).get("version")
        if ext_ver != version:
            sys.exit(
                f"Error: Stale {label} manifest version '{ext_ver}' != workspace version '{version}'. "
                "Run `pnpm run ext:build:firefox` first."
            )
        dest_ext = publish_dir / dest_name
        shutil.rmtree(dest_ext, ignore_errors=True)
        shutil.copytree(src_dir, dest_ext)

    maybe_authenticode_sign(publish_dir / "MinDownloader.exe")

    print("3/5 Packaging Portable ZIP...")
    build_portable_zip(publish_dir, version)

    if args.portable_only:
        return

    makensis = find_makensis()
    if not makensis:
        sys.exit("Error: makensis.exe not found. Install NSIS (https://nsis.sourceforge.io) or pass --portable-only.")

    nsis_dir = target_dir / "release" / "bundle" / "nsis"
    nsis_dir.mkdir(parents=True, exist_ok=True)
    out_nsis = nsis_dir / f"Min Downloader_{version}_x64-setup.exe"

    print("4/5 Compiling Pure Rust Native NSIS installer (installer/mindownloader.nsi)...")
    subprocess.run(
        [
            makensis,
            f"/DPRODUCT_VERSION={version}",
            f"/DPUBLISH_DIR={publish_dir}",
            f"/DICON_PATH={CANONICAL_ICON}",
            f"/DOUT_FILE={out_nsis}",
            str(NSI_SCRIPT),
        ],
        cwd=ROOT,
        check=True,
    )

    maybe_authenticode_sign(out_nsis)
    maybe_ed25519_sign(out_nsis, version, target_dir)
    print(f"Built Pure Rust Native NSIS setup: {out_nsis} ({out_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")

    if args.with_glass_setup:
        print("5/5 Preparing payload & building Pure Rust GPUI MinDownloaderSetup.exe...")
        subprocess.run([sys.executable, str(ROOT / "scripts" / "prepare-installer-payload.py")], cwd=ROOT, check=True)
        subprocess.run(
            ["cargo", "build", "-p", "mindownloader-setup", "--release", "--features", "embed-payload"],
            cwd=ROOT,
            check=True,
        )
        setup_exe = target_dir / "release" / "MinDownloaderSetup.exe"
        subprocess.run([str(setup_exe), "--smoke-test"], cwd=ROOT, check=True)
        maybe_authenticode_sign(setup_exe)
        subprocess.run(
            [sys.executable, str(ROOT / "scripts" / "prepare-installer-payload.py"), "--stage-release"],
            cwd=ROOT,
            check=True,
        )


if __name__ == "__main__":
    main()
