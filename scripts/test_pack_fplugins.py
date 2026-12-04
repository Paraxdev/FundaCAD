"""Tests for scripts/pack-fplugins.py: python scripts/test_pack_fplugins.py"""

import importlib.util
import json
import os
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("pack_fplugins", os.path.join(HERE, "pack-fplugins.py"))
pf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pf)


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(data if isinstance(data, bytes) else data.encode("utf-8"))


class PackTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = os.path.join(self.tmp.name, "plugins")
        self.out = os.path.join(self.tmp.name, "out")
        knurl = os.path.join(self.root, "Acme.Knurl")
        write(os.path.join(knurl, "manifest.json"), json.dumps({
            "format": 1, "hostApi": "1.3", "id": "Acme.Knurl", "name": "Knurl", "version": "1.0.0",
            "summary": "Knurled grip\n  on picked faces.", "author": {"name": "Acme"},
            "grants": ["document.read", "geometry.build"], "geometryWasm": "geometry.wasm",
        }))
        write(os.path.join(knurl, "geometry.wasm"), b"\0asm\1\0\0\0")
        write(os.path.join(knurl, "ui", "form.json"), "{}")
        write(os.path.join(knurl, "geometry-rs", "Cargo.toml"), "[package]")
        write(os.path.join(self.root, "Acme.Native", "manifest.json"), json.dumps({"id": "Acme.Native", "name": "N"}))

    def tearDown(self):
        self.tmp.cleanup()

    def test_packs_only_format_plugins_and_indexes_them(self):
        index = pf.build(self.out, "v2-experimental", "Owner/Repo", self.root)
        self.assertEqual(index["schema"], 1)
        [p] = index["plugins"]
        self.assertEqual(p["file"], "Acme.Knurl-1.0.0.fplugin")
        self.assertEqual(p["url"], "https://github.com/Owner/Repo/releases/download/v2-experimental/Acme.Knurl-1.0.0.fplugin")
        self.assertEqual(p["summary"], "Knurled grip on picked faces.")
        self.assertEqual(p["author"], "Acme")
        self.assertEqual(p["intents"], ["document.read", "geometry.build"])
        self.assertIsNone(p["icon"])
        with zipfile.ZipFile(os.path.join(self.out, p["file"])) as z:
            self.assertEqual(sorted(z.namelist()), ["geometry.wasm", "manifest.json", "ui/form.json"])
        self.assertEqual(pf.check(self.out, self.root), [])

    def test_same_sources_pack_to_the_same_bytes(self):
        first = pf.build(self.out, "t", root=self.root)["plugins"][0]["sha256"]
        self.assertEqual(pf.build(self.out, "t", root=self.root)["plugins"][0]["sha256"], first)

    def test_check_finds_a_changed_package(self):
        index = pf.build(self.out, "t", root=self.root)
        with open(os.path.join(self.out, index["plugins"][0]["file"]), "ab") as fh:
            fh.write(b"x")
        self.assertTrue(pf.check(self.out, self.root))

    def test_check_finds_a_plugin_left_out(self):
        pf.build(self.out, "t", root=self.root)
        other = os.path.join(self.root, "Acme.Other")
        write(os.path.join(other, "manifest.json"), json.dumps({
            "format": 1, "hostApi": "1.0", "id": "Acme.Other", "name": "O", "version": "0.1.0"}))
        self.assertTrue(pf.check(self.out, self.root))


if __name__ == "__main__":
    unittest.main()
