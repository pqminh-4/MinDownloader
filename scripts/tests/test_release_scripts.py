"""Unit tests for Min Downloader Tauri v2 release & packaging automation scripts."""

from __future__ import annotations

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SCRIPTS_DIR = ROOT / "scripts"


def load_module(name: str, file_name: str):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS_DIR / file_name)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class TestReleaseScripts(unittest.TestCase):
    def test_workspace_version_parity_and_tag_validation(self) -> None:
        prep = load_module("prepare_installer_payload", "prepare-installer-payload.py")
        product, version = prep.verify_version_parity(ROOT)
        self.assertEqual(product, "Min Downloader")
        self.assertRegex(version, r"^\d+\.\d+\.\d+$")

        # Tag mismatch must fail fast
        with self.assertRaises(ValueError):
            prep.verify_version_parity(ROOT, expected_tag="v99.99.99")

        # Exact tag must pass
        _, ver2 = prep.verify_version_parity(ROOT, expected_tag=f"v{version}")
        self.assertEqual(ver2, version)

    def test_resolve_exact_nsis_exe_refuses_stale_older_version(self) -> None:
        prep = load_module("prepare_installer_payload", "prepare-installer-payload.py")
        with tempfile.TemporaryDirectory() as td:
            nsis_dir = Path(td)
            # Only an older stale installer exists
            (nsis_dir / "Min Downloader_1.0.6_x64-setup.exe").write_bytes(b"stale")
            with self.assertRaises(FileNotFoundError):
                prep.resolve_exact_nsis_exe(nsis_dir, "Min Downloader", "1.1.3")

            # Exact version exists -> accepted
            exact = nsis_dir / "Min Downloader_1.1.3_x64-setup.exe"
            exact.write_bytes(b"fresh")
            self.assertEqual(
                prep.resolve_exact_nsis_exe(nsis_dir, "Min Downloader", "1.1.3"),
                exact,
            )

    def test_verify_extension_dist_rejects_stale_version_and_missing_files(self) -> None:
        prep = load_module("prepare_installer_payload", "prepare-installer-payload.py")
        with tempfile.TemporaryDirectory() as td:
            dist = Path(td) / "dist"
            dist.mkdir()
            for fname in prep.REQUIRED_EXT_FILES:
                (dist / fname).write_text("ok", encoding="utf-8")
            (dist / "manifest.json").write_text(
                json.dumps({"version": "1.0.6"}), encoding="utf-8"
            )
            with self.assertRaises(ValueError):
                prep.verify_extension_dist(dist, "1.1.3", "Chrome MV3")

            (dist / "manifest.json").write_text(
                json.dumps({"version": "1.1.3"}), encoding="utf-8"
            )
            prep.verify_extension_dist(dist, "1.1.3", "Chrome MV3")

            (dist / "alt-bypass.js").unlink()
            with self.assertRaises(ValueError):
                prep.verify_extension_dist(dist, "1.1.3", "Chrome MV3")

    def test_build_portable_zip_contains_exe_flag_and_extension(self) -> None:
        import zipfile

        prep = load_module("prepare_installer_payload", "prepare-installer-payload.py")
        _, version = prep.verify_version_parity(ROOT)
        with tempfile.TemporaryDirectory() as td:
            td_path = Path(td)
            fake_exe = td_path / "min-downloader.exe"
            fake_exe.write_bytes(b"MZ-fake-portable-exe")
            ext_dist = td_path / "ext-dist"
            ext_dist.mkdir()
            for fname in prep.REQUIRED_EXT_FILES:
                (ext_dist / fname).write_text("ok", encoding="utf-8")
            (ext_dist / "manifest.json").write_text(
                json.dumps({"version": version}), encoding="utf-8"
            )
            out_zip = prep.build_portable_zip(
                root=ROOT,
                release_exe=fake_exe,
                ext_dist=ext_dist,
                out_dir=td_path / "out",
            )
            self.assertTrue(out_zip.is_file())
            with zipfile.ZipFile(out_zip, "r") as zf:
                names = set(zf.namelist())
                self.assertIn("min-downloader.exe", names)
                self.assertIn("portable.flag", names)
                self.assertIn("browser-extension/manifest.json", names)

    def test_updater_manifest_schema_and_changelog_parser(self) -> None:
        upd = load_module("generate_updater_manifest", "generate-updater-manifest.py")
        name, ver = upd.read_metadata(ROOT)
        self.assertEqual(name, "Min Downloader")
        self.assertRegex(ver, r"^\d+\.\d+\.\d+$")

        manifest = upd.build_manifest_dict(
            version=f"v{ver}",
            notes="- Tauri v2 + Rust min-core Studio",
            signature="dW50cnVzdGVkIGNvbW1lbnQ6...",
            local_nsis_filename=f"Min Downloader_{ver}_x64-setup.exe",
            pub_date="2026-12-26T06:00:00Z",
        )
        self.assertEqual(manifest["version"], ver)
        self.assertEqual(
            manifest["platforms"]["windows-x86_64"]["url"],
            f"https://github.com/pqminh-4/MinDownloader/releases/download/v{ver}/Min.Downloader_{ver}_x64-setup.exe",
        )

        section = upd.extract_changelog_section(
            (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"),
            ver,
        )
        self.assertIsNotNone(section)
        assert section is not None
        self.assertIn(f"v{ver}", section)

    def test_verify_signed_version_in_sig_blocks_replay_and_downgrade(self) -> None:
        import base64

        upd = load_module("generate_updater_manifest", "generate-updater-manifest.py")

        def make_sig(trusted_comment: str) -> str:
            payload = (
                "untrusted comment: signature from tauri secret key\n"
                "RWQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n"
                f"trusted comment: {trusted_comment}\n"
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\n"
            )
            return base64.b64encode(payload.encode("utf-8")).decode("ascii")

        # Valid signed version passes
        upd.verify_signed_version_in_sig(
            make_sig("timestamp:1700000000\tfile:Min.Downloader_4.1.1_x64-setup.exe\tversion:4.1.1"),
            "4.1.1",
        )
        # Missing version token (legacy signature replay) must fail
        with self.assertRaises(ValueError):
            upd.verify_signed_version_in_sig(
                make_sig("timestamp:1700000000\tfile:Min.Downloader_4.1.0_x64-setup.exe"),
                "4.1.1",
            )
        # Version mismatch (downgrade attack) must fail
        with self.assertRaises(ValueError):
            upd.verify_signed_version_in_sig(
                make_sig("timestamp:1700000000\tfile:setup.exe\tversion:4.0.0"),
                "4.1.1",
            )

    def test_winget_manifest_has_both_scopes_and_upgrade_behavior(self) -> None:
        wg = load_module("generate_winget_manifest", "generate-winget-manifest.py")
        with tempfile.TemporaryDirectory() as td:
            td_path = Path(td)
            fake_exe = td_path / "Min Downloader_1.1.3_x64-setup.exe"
            fake_exe.write_bytes(b"MZ-fake-nsis-payload")
            files = wg.generate("1.1.3", fake_exe, td_path / "out")
            self.assertEqual(len(files), 3)
            inst_yaml = files[1].read_text(encoding="utf-8")
            self.assertIn("UpgradeBehavior: install", inst_yaml)
            self.assertIn("AppsAndFeaturesEntries:", inst_yaml)
            self.assertIn("Scope: user", inst_yaml)
            self.assertIn("Scope: machine", inst_yaml)
            self.assertIn("Silent: /S /CurrentUser", inst_yaml)
            self.assertIn("Silent: /S /AllUsers", inst_yaml)


if __name__ == "__main__":
    unittest.main()
