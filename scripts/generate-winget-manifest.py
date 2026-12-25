"""
Generates WinGet v1.6 package manifests for Min Downloader releases
(supports both `user` and `machine` scopes, UpgradeBehavior, and AppsAndFeaturesEntries).
Usage:
  python scripts/generate-winget-manifest.py --installer <path-to-setup.exe> --version 4.0.0
"""

from __future__ import annotations

import argparse
import hashlib
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_REPO = "pqminh-4/MinDownloader"


def sha256_upper(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest().upper()


def normalize_asset(name: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", ".", name).strip(".")


def generate(version: str, installer: Path, out_dir: Path, repo: str = DEFAULT_REPO) -> list[Path]:
    ver = version.strip().lstrip("v")
    digest = sha256_upper(installer)
    url = f"https://github.com/{repo}/releases/download/v{ver}/{normalize_asset(installer.name)}"
    pkg_id = "MinStudio.MinDownloader"
    target = out_dir / ver
    target.mkdir(parents=True, exist_ok=True)

    version_yaml = target / f"{pkg_id}.yaml"
    installer_yaml = target / f"{pkg_id}.installer.yaml"
    locale_yaml = target / f"{pkg_id}.locale.en-US.yaml"

    version_yaml.write_text(
        f"""PackageIdentifier: {pkg_id}
PackageVersion: {ver}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
""",
        encoding="utf-8",
    )

    installer_yaml.write_text(
        f"""PackageIdentifier: {pkg_id}
PackageVersion: {ver}
InstallerType: nullsoft
UpgradeBehavior: install
InstallModes:
  - interactive
  - silent
AppsAndFeaturesEntries:
  - DisplayName: Min Downloader
    Publisher: Min Studio
    DisplayVersion: {ver}
    InstallerType: nullsoft
Installers:
  - Architecture: x64
    Scope: user
    InstallerUrl: {url}
    InstallerSha256: {digest}
    InstallerSwitches:
      Silent: /S /CurrentUser
      SilentWithProgress: /P /CurrentUser
  - Architecture: x64
    Scope: machine
    InstallerUrl: {url}
    InstallerSha256: {digest}
    InstallerSwitches:
      Silent: /S /AllUsers
      SilentWithProgress: /P /AllUsers
ManifestType: installer
ManifestVersion: 1.6.0
""",
        encoding="utf-8",
    )

    locale_yaml.write_text(
        f"""PackageIdentifier: {pkg_id}
PackageVersion: {ver}
PackageLocale: en-US
Publisher: Min Studio
PublisherUrl: https://github.com/{repo}
PackageName: Min Downloader
PackageUrl: https://github.com/{repo}
License: MIT
ShortDescription: Pure Rust multi-segment download accelerator with 4K HLS/yt-dlp Media Studio and Chrome/Edge/Firefox MV3 integration.
ReleaseNotesUrl: https://github.com/{repo}/releases/tag/v{ver}
ManifestType: defaultLocale
ManifestVersion: 1.6.0
""",
        encoding="utf-8",
    )

    return [version_yaml, installer_yaml, locale_yaml]


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate WinGet v1.6 manifests for Min Downloader")
    parser.add_argument("--version", required=True)
    parser.add_argument("--installer", required=True, type=Path)
    parser.add_argument("--out-dir", type=Path, default=ROOT / "dist-winget")
    parser.add_argument("--repo", default=DEFAULT_REPO)
    args = parser.parse_args()

    files = generate(args.version, args.installer, args.out_dir, args.repo)
    for f in files:
        print(f"Generated WinGet manifest: {f}")


if __name__ == "__main__":
    main()
