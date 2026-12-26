"""Tests for packaging/fc2/update-feed.py and the release guard: python scripts/test_update_feed.py"""

import base64
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOL = os.path.join(REPO, "packaging", "fc2", "update-feed.py")
WORKFLOW = os.path.join(REPO, ".github", "workflows", "fc2-app.yml")
spec = importlib.util.spec_from_file_location("update_feed", TOOL)
uf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(uf)

BASE = "https://github.com/Paraxdev/FundaCAD/releases/download"
SETUP = "fc2-windows-x86_64-setup"


def feed(key=SETUP, tag="v2-experimental"):
    return {"version": "2.0.0-indev.3", "platforms": {key: {"signature": "x", "url": f"{BASE}/{tag}/a.exe"}}}


def signature():
    raw = b"ED" + uf.KEY_ID.to_bytes(8, "little") + bytes(64)
    text = "untrusted comment: x\n" + base64.b64encode(raw).decode() + "\n"
    return base64.b64encode(text.encode()).decode()


def run(*args):
    return subprocess.run([sys.executable, TOOL, *args], capture_output=True, text=True)


class FeedTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.out = os.path.join(self.tmp.name, "latest.json")

    def check(self, data):
        with open(self.out, "w", encoding="utf-8") as fh:
            json.dump(data, fh)
        return run("--check", self.out).returncode

    def test_a_feed_of_fc2_keys_passes_and_a_fundacad_1_key_does_not(self):
        self.assertEqual(self.check(feed()), 0)
        for key in ("windows-x86_64", "windows-x86_64-nsis", "darwin-aarch64-app", "xfc2-linux", "FC2-linux"):
            self.assertEqual(self.check(feed(key)), 4, key)
        mixed = feed()
        mixed["platforms"]["linux-x86_64"] = mixed["platforms"][SETUP]
        self.assertEqual(len(uf.feed_problems(mixed)), 1)

    def test_a_download_on_a_fundacad_1_tag_is_refused(self):
        for tag in ("beta", "development", "Beta", "%62eta"):
            self.assertEqual(self.check(feed(tag=tag)), 4, tag)
        for tag in ("v2-beta", "beta2", "v2.0.0"):
            self.assertEqual(self.check(feed(tag=tag)), 0, tag)

    def write_feed(self, tag):
        name = uf.PLATFORMS[SETUP]
        for file, text in ((name, "setup"), (name + ".sig", signature())):
            with open(os.path.join(self.tmp.name, file), "w", encoding="ascii") as fh:
                fh.write(text)
        return run(self.tmp.name, "2.0.0-indev.3", f"{BASE}/{tag}", self.out).returncode

    def test_a_refused_feed_is_never_written(self):
        self.assertEqual(self.write_feed("beta"), 4)
        self.assertFalse(os.path.exists(self.out))
        self.assertEqual(self.write_feed("v2-experimental"), 0)
        with open(self.out, encoding="utf-8") as fh:
            self.assertEqual(list(json.load(fh)["platforms"]), [SETUP])

    def test_every_platform_key_is_out_of_fundacad_1s_reach(self):
        self.assertEqual([k for k in uf.PLATFORMS if not k.startswith("fc2-")], [])


class ReleaseTests(unittest.TestCase):
    def test_the_guard_refuses_fundacad_1s_tags_and_a_latest_with_a_suffix(self):
        cases = [
            ("v2-experimental", "2.0.0-indev.9", "false", 0),
            ("v2.0.0", "2.0.0", "true", 0),
            ("v2-beta", "2.0.0-beta.1", "false", 0),
            ("beta", "2.0.0-beta.1", "false", 4),
            ("development", "2.0.0", "false", 4),
            ("refs/tags/beta", "2.0.0", "false", 4),
            ("v2-beta", "2.0.0-beta.1", "true", 4),
            ("v2.0.0-rc.1", "2.0.0-rc.1", "false", 0),
            ("v2.0.0-rc.1", "2.0.0-rc.1", "true", 4),
            ("v2.0.0-rc.1", "2.0.0-rc.2", "false", 4),
            ("v2.0.0", "2.0.1", "true", 4),
            ("v2-rc", "2.0.0-rc.1", "false", 0),
            ("v2-rc", "2.0.0", "false", 0),
            ("v2-rc", "2.0.0", "true", 4),
            ("v2-rc", "2.1.0-indev.4", "false", 4),
            ("v2-experimental", "2.0.0-rc.1", "false", 4),
            ("v2-experimental", "2.0.0", "false", 4),
            ("v2.0.0", "2.0", "true", 4),
            ("v2.0.0", "", "true", 4),
            ("v2.0.0", "2.0.0", "", 4),
            ("", "2.0.0", "false", 4),
        ]
        for tag, version, latest, want in cases:
            got = run("--check-release", tag, version, latest).returncode
            self.assertEqual(got, want, (tag, version, latest))

    def test_versions_sort_from_develop_over_the_candidate_to_the_finished_one(self):
        order = ["2.0.0-indev.900", "2.0.0-rc.2", "2.0.0-rc.10", "2.0.0", "2.1.0-indev.901", "2.1.0-rc.1"]
        for i, a in enumerate(order):
            for j, b in enumerate(order):
                self.assertEqual(run("--after", a, "v" + b).returncode, 0 if i > j else 1, (a, b))

    def test_develops_version_is_in_one_place(self):
        with open(os.path.join(REPO, "crates", "fundacad-app", "VERSION"), encoding="utf-8") as fh:
            self.assertRegex(fh.read(), r"^\d+\.\d+\.\d+-indev\.0\n$")
        with open(WORKFLOW, encoding="utf-8") as fh:
            self.assertNotRegex(fh.read(), r"\d-indev")

    def test_the_publish_job_checks_the_values_it_publishes_with_first(self):
        with open(WORKFLOW, encoding="utf-8") as fh:
            job = fh.read().split("\n  fc2-experimental:\n")[1].split("\n  fc2-release:\n")[0]
        guard = job.index('--check-release "$TAG" "$VERSION" "$LATEST"')
        writes = [m.start() for m in re.finditer(r"gh release (?:create|edit|upload|delete-asset)|gh api -X", job)]
        self.assertGreater(len(writes), 5)
        self.assertLess(guard, min(writes))
        marks = re.findall(r"--latest\S*", job)
        self.assertEqual(marks, ['--latest="$LATEST"'] * 2)


if __name__ == "__main__":
    unittest.main()
