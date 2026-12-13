"""
Builds the official Min Downloader Avalonia (.NET 10 + Rust min-core) release artifacts:
  1. Compiles `crates/min-core` in Release mode -> `min_core.dll`
  2. Publishes Avalonia app (`win-x64`, self-contained, ReadyToRun)
  3. Bundles `browser-extension/dist` into `<publish_dir>/browser-extension/`
  4. Packages Portable `.zip` with `portable.flag` -> `dist-portable/Min Downloader_<ver>_x64-Portable.zip`
  5. Compiles `installer/avalonia.nsi` -> `<target_dir>/release/bundle/nsis/Min Downloader_<ver>_x64-setup.exe`
  6. Signs NSIS installer with Ed25519 (Tauri/Minisign format with `version:<ver>` trusted comment) if key available
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AVALONIA_CSPROJ = ROOT / "apps" / "min-downloader-avalonia" / "MinDownloader.App" / "MinDownloader.App.csproj"
NSI_SCRIPT = ROOT / "installer" / "avalonia.nsi"
EXT_DIST = ROOT / "browser-extension" / "dist"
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


def read_version() -> str:
    pkg = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    return str(pkg["version"])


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
            # Drop portable.flag beside MinDownloader.exe so data stays in ./data/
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


def maybe_ed25519_sign(nsis_exe: Path, version: str) -> None:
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

    env = os.environ.copy()
    if key_file is not None:
        # Read key contents into TAURI_SIGNING_PRIVATE_KEY and pass -f cleanly
        env.pop("TAURI_SIGNING_PRIVATE_KEY", None)
    env.setdefault("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")

    pnpm = shutil.which("pnpm") or "pnpm"
    cmd = [pnpm, "tauri", "signer", "sign", "--app-version", version]
    if key_file is not None:
        cmd.extend(["-f", str(key_file)])
    cmd.append(str(nsis_exe))

    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    sig_file = Path(f"{nsis_exe}.sig")
    if sig_file.is_file():
        print(f"Ed25519 signed: {sig_file} (bound to v{version})")


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Avalonia Release NSIS & Portable packages")
    parser.add_argument("--portable-only", action="store_true", help="Only build Portable ZIP")
    parser.add_argument("--skip-publish", action="store_true", help="Reuse existing publish directory")
    args = parser.parse_args()

    version = read_version()
    target_dir = cargo_target_dir()
    publish_dir = (
        ROOT
        / "apps"
        / "min-downloader-avalonia"
        / "MinDownloader.App"
        / "bin"
        / "Release"
        / "net10.0-windows"
        / "win-x64"
        / "publish"
    )

    if not args.skip_publish:
        print("1/4 Building Rust min-core (--release)...")
        subprocess.run(["cargo", "build", "-p", "min-core", "--release"], cwd=ROOT, check=True)

        print("2/4 Publishing Avalonia (.NET 10 win-x64 self-contained)...")
        subprocess.run(
            [
                "dotnet",
                "publish",
                str(AVALONIA_CSPROJ),
                "-c",
                "Release",
                "-r",
                "win-x64",
                "--self-contained",
                "true",
                "-p:PublishReadyToRun=true",
                "-p:DebugType=None",
                "-p:DebugSymbols=false",
            ],
            cwd=ROOT,
            check=True,
        )

    # Ensure fresh min_core.dll and browser-extension/dist are staged in publish_dir
    core_dll = target_dir / "release" / "min_core.dll"
    if not core_dll.is_file():
        sys.exit(f"Error: Missing {core_dll}")
    shutil.copy2(core_dll, publish_dir / "min_core.dll")

    if EXT_DIST.is_dir():
        dest_ext = publish_dir / "browser-extension"
        shutil.rmtree(dest_ext, ignore_errors=True)
        shutil.copytree(EXT_DIST, dest_ext)
    else:
        print(f"Warning: {EXT_DIST} not found — run `pnpm run ext:build` first.", file=sys.stderr)

    maybe_authenticode_sign(publish_dir / "MinDownloader.exe")

    print("3/4 Packaging Portable ZIP...")
    build_portable_zip(publish_dir, version)

    if args.portable_only:
        return

    makensis = find_makensis()
    if not makensis:
        sys.exit("Error: makensis.exe not found. Install NSIS (https://nsis.sourceforge.io) or pass --portable-only.")

    nsis_dir = target_dir / "release" / "bundle" / "nsis"
    nsis_dir.mkdir(parents=True, exist_ok=True)
    out_nsis = nsis_dir / f"Min Downloader_{version}_x64-setup.exe"

    print("4/4 Compiling Avalonia NSIS installer...")
    subprocess.run(
        [
            makensis,
            f"/DPRODUCT_VERSION={version}",
            f"/DPUBLISH_DIR={publish_dir}",
            f"/DICON_PATH={ROOT / 'src-tauri' / 'icons' / 'icon.ico'}",
            f"/DOUT_FILE={out_nsis}",
            str(NSI_SCRIPT),
        ],
        cwd=ROOT,
        check=True,
    )

    maybe_authenticode_sign(out_nsis)
    maybe_ed25519_sign(out_nsis, version)
    print(f"Built Avalonia NSIS setup: {out_nsis} ({out_nsis.stat().st_size / (1024 * 1024):.2f} MiB)")


if __name__ == "__main__":
    main()
