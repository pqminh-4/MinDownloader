"""
Min Downloader — Signed Release & Tauri v2 Updater Manifest (`latest.json`) Automation

Modes:
  1. Default (`python scripts/generate-updater-manifest.py`):
     Reads `src-tauri/target/release/bundle/nsis/Min Downloader_<ver>_x64-setup.exe.sig`
     and writes `src-tauri/target/release/bundle/latest.json` with GitHub Releases-normalized URLs.

  2. `--build-signed`:
     Loads `TAURI_SIGNING_PRIVATE_KEY` (from env or `~/.tauri/min-downloader.key`),
     runs `pnpm run package:all`, and generates `latest.json`.

  3. `--publish`:
     Validates all release artifacts (GlassSetup.exe, NSIS -setup.exe, .sig, MSI, latest.json),
     computes SHA-256 hashes, and creates/updates the GitHub Release `v<ver>` via `gh` CLI.

  4. `--self-test`:
     Runs unit assertions on GitHub filename normalization and `latest.json` schema generation.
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
BUNDLE_DIR = ROOT / "src-tauri" / "target" / "release" / "bundle"
NSIS_DIR = BUNDLE_DIR / "nsis"
MSI_DIR = BUNDLE_DIR / "msi"
DEFAULT_REPO = "pqminh-4/MinDownloader"
DEFAULT_KEY_PATH = Path.home() / ".tauri" / "min-downloader.key"


def read_metadata() -> tuple[str, str]:
    conf = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
    return str(conf["productName"]), str(conf["version"])


def normalize_github_asset_name(local_filename: str) -> str:
    """
    GitHub Releases converts spaces and non-standard characters in uploaded asset filenames to `.`.
    For example: `Min Downloader_1.0.2_x64-setup.exe` -> `Min.Downloader_1.0.2_x64-setup.exe`.
    """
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


def resolve_release_notes(version: str, notes_arg: str | None, notes_file: str | None) -> str:
    if notes_file:
        return Path(notes_file).read_text(encoding="utf-8").strip()
    if notes_arg:
        return notes_arg.strip()
    return (
        f"### Min Downloader v{version}\n"
        "- **Giao diện Modern Native Minimalist (v3)**: Thiết kế lại toàn diện theo phong cách tối giản tinh gọn (Obsidian Slate & Clean Paper Mica), gộp thanh công cụ còn 1 tầng 48px, danh sách tải dạng hàng hiện đại thích ứng `@container`, nút thao tác ẩn hiện khi hover, thanh chọn hàng loạt ngữ cảnh và bảng chi tiết **Right Slide-Over Inspector** mặc định thu gọn.\n"
        "- **Thanh tiến trình mới `LiquidProgressBar` & `SegmentCanvas`**: Thanh tiến trình mượt mà 60–120 FPS bằng GPU `scaleX` kèm vệt sáng lướt nhẹ, hợp nhất cùng dải phân đoạn đa luồng và biểu đồ tốc độ vẽ bằng **HTML5 Canvas Retina** (hỗ trợ hover xem chi tiết từng luồng) trên cả Inspector, cửa sổ Popup tải và Mini Dropzone.\n"
        "- **Tối ưu hiệu năng toàn diện**: Loại bỏ lớp phủ nhiễu SVG & `backdrop-filter` chồng tầng, áp dụng **Structural Sharing + Idle Bailout** và cô lập re-render theo từng dòng tải (`React.memo`) giúp app chạy nhẹ và cực mượt ngay cả khi tải nhiều tệp cùng lúc.\n"
        "- **Chuyển chế độ Sáng/Tối thông minh 1-chạm**: Tự nhận diện chính xác chế độ thực tế của hệ điều hành Windows (`matchMedia` + Tauri native theme) và lật thẳng Sáng ↔ Tối chỉ trong 1 lần bấm (chuột phải vào nút để quay lại chế độ Theo hệ điều hành)."
    )


def generate_manifest(repo: str, notes_arg: str | None, notes_file: str | None) -> Path:
    product_name, version = read_metadata()
    nsis_exe = NSIS_DIR / f"{product_name}_{version}_x64-setup.exe"
    sig_file = NSIS_DIR / f"{product_name}_{version}_x64-setup.exe.sig"

    if not nsis_exe.is_file():
        sys.exit(f"Error: Signed NSIS installer missing: {nsis_exe}")
    if not sig_file.is_file():
        sys.exit(
            f"Error: Ed25519 signature file missing: {sig_file}\n"
            "Make sure TAURI_SIGNING_PRIVATE_KEY is set when running `pnpm tauri build`."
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

    out_path = BUNDLE_DIR / "latest.json"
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
    print("Running `pnpm run package:all` with Ed25519 signing enabled...")
    res = subprocess.run([pnpm, "run", "package:all"], cwd=ROOT, env=env)
    if res.returncode != 0:
        sys.exit(res.returncode)

    generate_manifest(repo, notes_arg, notes_file)


def publish_release(repo: str, notes_arg: str | None, notes_file: str | None) -> None:
    product_name, version = read_metadata()
    tag = f"v{version}"

    manifest_path = generate_manifest(repo, notes_arg, notes_file)
    glass_exe = BUNDLE_DIR / f"{product_name}_{version}_x64-GlassSetup.exe"
    nsis_exe = NSIS_DIR / f"{product_name}_{version}_x64-setup.exe"
    nsis_sig = NSIS_DIR / f"{product_name}_{version}_x64-setup.exe.sig"
    msi_file = MSI_DIR / f"{product_name}_{version}_x64_en-US.msi"

    assets = [p for p in (glass_exe, nsis_exe, nsis_sig, msi_file, manifest_path) if p.is_file()]
    missing = [p for p in (glass_exe, nsis_exe, nsis_sig, msi_file, manifest_path) if not p.is_file()]
    if missing:
        sys.exit("Error: Missing release artifacts:\n  " + "\n  ".join(str(m) for m in missing))

    notes_body = resolve_release_notes(version, notes_arg, notes_file)
    checksum_lines = [
        f"{sha256_file(p)}  {normalize_github_asset_name(p.name)}"
        for p in (glass_exe, nsis_exe, msi_file)
    ]
    full_notes = (
        f"{notes_body}\n\n"
        "### SHA-256 Checksums\n"
        "```text\n"
        + "\n".join(checksum_lines)
        + "\n```\n"
    )

    tmp_notes = BUNDLE_DIR / f"release-notes-{tag}.md"
    tmp_notes.write_text(full_notes, encoding="utf-8")

    gh = shutil.which("gh") or "gh"
    check = subprocess.run(
        [gh, "release", "view", tag, "--repo", repo],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    if check.returncode == 0:
        print(f"Release {tag} already exists — uploading updated assets with --clobber...")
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
        print(f"Creating GitHub Release {tag} on {repo}...")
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
    assert normalize_github_asset_name("Min Downloader_1.0.2_x64-setup.exe") == "Min.Downloader_1.0.2_x64-setup.exe"
    assert normalize_github_asset_name("Min Downloader_1.0.2_x64-GlassSetup.exe") == "Min.Downloader_1.0.2_x64-GlassSetup.exe"
    sample = build_manifest_dict(
        version="v1.0.2",
        notes="- Auto-updater support",
        signature="dW50cnVzdGVkIGNvbW1lbnQ6...",
        local_nsis_filename="Min Downloader_1.0.2_x64-setup.exe",
        pub_date="2026-12-03T06:00:00Z",
    )
    assert sample["version"] == "1.0.2"
    assert sample["pub_date"] == "2026-12-03T06:00:00Z"
    win = sample["platforms"]["windows-x86_64"]
    assert win["url"] == "https://github.com/pqminh-4/MinDownloader/releases/download/v1.0.2/Min.Downloader_1.0.2_x64-setup.exe"
    assert win["signature"] == "dW50cnVzdGVkIGNvbW1lbnQ6..."
    print("Self-test passed (normalize_github_asset_name + latest.json schema OK).")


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
