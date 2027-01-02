#!/usr/bin/env python3
"""Exercise the codec policy with synthetic APK inventories; no Android SDK needed."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile


SCRIPT = Path(__file__).with_name("android-package-manifest.py")


class ManifestTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name)
        self.apk = root / "test.apk"
        self.manifest = root / "package.json"
        self.kit = root / "libavformat.so"
        self.kit.write_bytes(b"aligned codec")
        self.plugins = root / "list.json"

    def record(self, plugins, codec=None):
        self.plugins.write_text(json.dumps(plugins), encoding="utf-8")
        with zipfile.ZipFile(self.apk, "w") as archive:
            archive.writestr("lib/arm64-v8a/libcanvas.so", b"canvas")
            if codec is not None:
                archive.writestr("lib/arm64-v8a/libavformat.so", codec)
        return subprocess.run(
            [sys.executable, str(SCRIPT), "record", str(self.apk), str(self.manifest),
             "test-revision", "arm64-v8a", str(self.kit), "--plugin-list", str(self.plugins)],
            capture_output=True, text=True, check=False)

    def test_brush_only_can_omit_codec_and_manifest_verifies(self):
        result = self.record(["ink", "sidebar", "wheel"])
        self.assertEqual(result.returncode, 0, result.stderr)
        verify = subprocess.run(
            [sys.executable, str(SCRIPT), "verify", str(self.apk), str(self.manifest),
             "test-revision", "arm64-v8a"], capture_output=True, text=True, check=False)
        self.assertEqual(verify.returncode, 0, verify.stderr)
        with zipfile.ZipFile(self.apk, "a") as archive:
            archive.writestr("modified", b"tampered")
        verify = subprocess.run(
            [sys.executable, str(SCRIPT), "verify", str(self.apk), str(self.manifest),
             "test-revision", "arm64-v8a"], capture_output=True, text=True, check=False)
        self.assertNotEqual(verify.returncode, 0)

    def test_media_requires_codec(self):
        result = self.record(["ink", "media"])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("requires libavformat", result.stderr)

    def test_media_accepts_matching_codec(self):
        result = self.record(["media"], self.kit.read_bytes())
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_any_bundled_codec_must_match(self):
        for plugins in (["media"], ["ink"]):
            with self.subTest(plugins=plugins):
                result = self.record(plugins, b"wrong codec")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("differs", result.stderr)


if __name__ == "__main__":
    unittest.main()
