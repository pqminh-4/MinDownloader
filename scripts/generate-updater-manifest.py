"""
Min Downloader — Signed Release & Auto-Updater Manifest (`latest.json`) Automation (Pure Rust GPUI v4).

Reads canonical metadata from `crates/mindownloader-gpui/Cargo.toml` (zero legacy `src-tauri/` dependency),
extracts release notes directly from `CHANGELOG.md`, and validates/publishes Pure Rust NSIS + Ed25519 `.sig`
+ Pure Rust GPUI MinSetup (`MinDownloaderSetup.exe`) + Portable `.zip` + Chrome/Firefox MV3 Extension `.zip` packages.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GPUI_CARGO = ROOT / "crates" / "mindownloader-gpui" / "Cargo.toml"
CHANGELOG_PATH = ROOT / "CHANGELOG.md"
PORTABLE_DIR = ROOT / "dist-portable"
EXT_DIR = ROOT / "browser-extension"
DEFAULT_REPO = "pqminh-4/MinDownloader"
DEFAULT_KEY_PATH = Path.home() / ".tauri" / "min-downloader.key"
PRODUCT_NAME = "Min Downloader"


def resolve_bundle_dir(root: Path = ROOT) -> Path:
    try:
        res = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=root,
            capture_output=True,
            text=True,
            check=True,
        )
        return Path(json.loads(res.stdout)["target_directory"]) / "release" / "bundle"
    except Exception:
        return root / "target" / "release" / "bundle"


def read_metadata(root: Path = ROOT) -> tuple[str, str]:
    cargo_path = root / "crates" / "mindownloader-gpui" / "Cargo.toml"
    text = cargo_path.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not m:
        raise ValueError(f"Version not found in {cargo_path}")
    return PRODUCT_NAME, m.group(1).strip()


def normalize_github_asset_name(local_filename: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", ".", local_filename).strip(".")


def build_manifest_dict(
    *,
    version: str,
    notes: str,
    signature: str,
    local_nsis_filename: str,
    repo: str = DEFAULT_REPO,
    pub_date: str | None = None,
) -> dict:
    clean_ver = version.strip().lstrip("v")
    gh_asset_name = normalize_github_asset_name(local_nsis_filename)
    timestamp = pub_date or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    return {
        "version": clean_ver,
        "notes": notes.strip(),
        "pub_date": timestamp,
        "platforms": {
            "windows-x86_64": {
                "signature": signature.strip(),
                "url": f"https://github.com/{repo}/releases/download/v{clean_ver}/{gh_asset_name}",
            }
        },
    }


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def extract_changelog_section(changelog_text: str, version: str) -> str | None:
    clean = re.escape(version.strip().lstrip("v"))
    pattern = re.compile(
        rf"^##\s+\[?v?{clean}\]?[^\n]*\n(.*?)(?=^##\s+|\Z)",
        re.MULTILINE | re.DOTALL,
    )
    m = pattern.search(changelog_text)
    if not m:
        return None
    body = m.group(1).strip()
    return f"### Min Downloader v{version.strip().lstrip('v')}\n{body}" if body else None


def resolve_release_notes(version: str, notes_arg: str | None, notes_file: str | None) -> str:
    if notes_file:
        return Path(notes_file).read_text(encoding="utf-8").strip()
    if notes_arg:
        return notes_arg.strip()
    if CHANGELOG_PATH.is_file():
        section = extract_changelog_section(CHANGELOG_PATH.read_text(encoding="utf-8"), version)
        if section:
            return section
    return f"### Min Downloader v{version}\n- Stability, security, and performance improvements."


def generate_manifest(repo: str, notes_arg: str | None, notes_file: str | None) -> Path:
    product_name, version = read_metadata()
    bdir = resolve_bundle_dir()
    nsis_dir = bdir / "nsis"
    nsis_exe = nsis_dir / f"{product_name}_{version}_x64-setup.exe"
    sig_file = nsis_dir / f"{product_name}_{version}_x64-setup.exe.sig"

    if not nsis_exe.is_file():
        sys.exit(f"Error: Signed NSIS installer missing: {nsis_exe}")
    if not sig_file.is_file():
        sys.exit(
            f"Error: Ed25519 signature file missing: {sig_file}\n"
            "Make sure TAURI_SIGNING_PRIVATE_KEY is set when building."
        )

    signature = sig_file.read_text(encoding="utf-8").strip()
    if not signature:
        sys.exit(f"Error: Empty signature file at {sig_file}")

    notes = resolve_release_notes(version, notes_arg, notes_file)
    manifest = build_manifest_dict(
        version=version,
        notes=notes,
        signature=signature,
        local_nsis_filename=nsis_exe.name,
        repo=repo,
    )

    out_path = bdir / "latest.json"
    out_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Generated updater manifest: {out_path}")
    print(f"  Version:  {manifest['version']}")
    print(f"  Asset:    {manifest['platforms']['windows-x86_64']['url']}")
    return out_path


def run_signed_build(repo: str, notes_arg: str | None, notes_file: str | None) -> None:
    env = os.environ.copy()
    if not env.get("TAURI_SIGNING_PRIVATE_KEY"):
        if DEFAULT_KEY_PATH.is_file():
            env["TAURI_SIGNING_PRIVATE_KEY"] = str(DEFAULT_KEY_PATH)
            env.setdefault("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")
            print(f"Loaded signing key from: {DEFAULT_KEY_PATH}")
        else:
            sys.exit(
                f"Error: TAURI_SIGNING_PRIVATE_KEY not set and default key not found at {DEFAULT_KEY_PATH}"
            )

    pnpm = shutil.which("pnpm") or "pnpm"
    print("Running `pnpm run package:all` with Pure Rust Ed25519 signing enabled...")
    res = subprocess.run([pnpm, "run", "package:all"], cwd=ROOT, env=env)
    if res.returncode != 0:
        sys.exit(res.returncode)

    generate_manifest(repo, notes_arg, notes_file)


def publish_release(repo: str, notes_arg: str | None, notes_file: str | None) -> None:
    product_name, version = read_metadata()
    tag = f"v{version}"
    bdir = resolve_bundle_dir()
    nsis_dir = bdir / "nsis"

    manifest_path = generate_manifest(repo, notes_arg, notes_file)
    setup_exe = bdir / f"{product_name}_{version}_x64-MinSetup.exe"
    nsis_exe = nsis_dir / f"{product_name}_{version}_x64-setup.exe"
    nsis_sig = nsis_dir / f"{product_name}_{version}_x64-setup.exe.sig"

    required = [setup_exe, nsis_exe, nsis_sig, manifest_path]
    missing = [p for p in required if not p.is_file()]
    if missing:
        sys.exit("Error: Missing release artifacts:\n  " + "\n  ".join(str(m) for m in missing))

    optional = [
        PORTABLE_DIR / f"{product_name}_{version}_x64-Portable.zip",
        EXT_DIR / f"min-downloader-extension-chrome-{version}.zip",
        EXT_DIR / f"min-downloader-extension-firefox-{version}.zip",
    ]
    assets = [*required, *[p for p in optional if p.is_file()]]

    notes_body = resolve_release_notes(version, notes_arg, notes_file)
    checksum_targets = [p for p in assets if p.suffix in (".exe", ".zip", ".msi")]
    checksum_lines = [
        f"{sha256_file(p)}  {normalize_github_asset_name(p.name)}"
        for p in checksum_targets
    ]
    full_notes = (
        f"{notes_body}\n\n"
        "### SHA-256 Checksums\n"
        "```text\n"
        + "\n".join(checksum_lines)
        + "\n```\n"
    )

    tmp_notes = bdir / f"release-notes-{tag}.md"
    tmp_notes.write_text(full_notes, encoding="utf-8")

    gh = shutil.which("gh") or "gh"
    check = subprocess.run(
        [gh, "release", "view", tag, "--repo", repo],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    if check.returncode == 0:
        cmd = [gh, "release", "upload", tag, "--repo", repo, "--clobber", *[str(a) for a in assets]]
        res = subprocess.run(cmd, cwd=ROOT)
        if res.returncode != 0:
            sys.exit(res.returncode)
        subprocess.run(
            [gh, "release", "edit", tag, "--repo", repo, "--notes-file", str(tmp_notes), "--latest"],
            cwd=ROOT,
            check=True,
        )
    else:
        cmd = [
            gh,
            "release",
            "create",
            tag,
            *[str(a) for a in assets],
            "--repo",
            repo,
            "--title",
            f"{product_name} {tag}",
            "--notes-file",
            str(tmp_notes),
            "--latest",
        ]
        res = subprocess.run(cmd, cwd=ROOT)
        if res.returncode != 0:
            sys.exit(res.returncode)

    print(f"Published release {tag} cleanly with latest.json auto-updater manifest!")


def run_self_test() -> None:
    name, ver = read_metadata()
    assert name == "Min Downloader" and re.match(r"^\d+\.\d+\.\d+", ver)
    assert normalize_github_asset_name("Min Downloader_4.0.0_x64-setup.exe") == "Min.Downloader_4.0.0_x64-setup.exe"
    assert normalize_github_asset_name("Min Downloader_4.0.0_x64-MinSetup.exe") == "Min.Downloader_4.0.0_x64-MinSetup.exe"
    sample = build_manifest_dict(
        version="v4.0.0",
        notes="- Pure Rust Native GPUI v4.0",
        signature="dW50cnVzdGVkIGNvbW1lbnQ6...",
        local_nsis_filename="Min Downloader_4.0.0_x64-setup.exe",
        pub_date="2026-12-25T06:00:00Z",
    )
    assert sample["version"] == "4.0.0"
    assert sample["pub_date"] == "2026-12-25T06:00:00Z"
    win = sample["platforms"]["windows-x86_64"]
    assert win["url"] == "https://github.com/pqminh-4/MinDownloader/releases/download/v4.0.0/Min.Downloader_4.0.0_x64-setup.exe"
    assert win["signature"] == "dW50cnVzdGVkIGNvbW1lbnQ6..."

    sample_changelog = "## [4.0.0] - 2026-12-25\n- Item A\n- Item B\n\n## [2.1.0] - 2026-12-23\n- Old\n"
    extracted = extract_changelog_section(sample_changelog, "4.0.0")
    assert extracted is not None and "Item A" in extracted and "Old" not in extracted
    print("Self-test passed (Cargo metadata + normalize_github_asset_name + latest.json schema + CHANGELOG parser OK).")


def main() -> None:
    parser = argparse.ArgumentParser(description="Min Downloader Signed Release & latest.json Helper")
    parser.add_argument("--repo", default=DEFAULT_REPO, help="GitHub owner/repo")
    parser.add_argument("--notes", default=None, help="Release notes markdown string")
    parser.add_argument("--notes-file", default=None, help="Path to markdown file for release notes")
    parser.add_argument("--build-signed", action="store_true", help="Build signed packages and generate latest.json")
    parser.add_argument("--publish", action="store_true", help="Publish built artifacts and latest.json to GitHub Releases")
    parser.add_argument("--self-test", action="store_true", help="Run unit self-test")
    args = parser.parse_args()

    if args.self_test:
        run_self_test()
    elif args.build_signed:
        run_signed_build(args.repo, args.notes, args.notes_file)
    elif args.publish:
        publish_release(args.repo, args.notes, args.notes_file)
    else:
        generate_manifest(args.repo, args.notes, args.notes_file)


if __name__ == "__main__":
    main()
