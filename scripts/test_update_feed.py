"""Tests for packaging/fc2/update-feed.py and the release guard: python scripts/test_update_feed.py"""

import base64
import importlib.util
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOL = os.path.join(REPO, "packaging", "fc2", "update-feed.py")
WORKFLOW = os.path.join(REPO, ".github", "workflows", "fc2-app.yml")
spec = importlib.util.spec_from_file_location("update_feed", TOOL)
uf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(uf)

BASE = "https://github.com/Paraxdev/FundaCAD/releases/download"
SETUP = "fc2-windows-x86_64-setup"
GIT_BASH = r"C:\Program Files\Git\bin\bash.exe"
BASH = GIT_BASH if os.name == "nt" and os.path.exists(GIT_BASH) else shutil.which("bash")


def feed(key=SETUP, tag="v2-experimental"):
    return {"version": "2.0.0-indev.3", "platforms": {key: {"signature": "x", "url": f"{BASE}/{tag}/a.exe"}}}


def signature():
    raw = b"ED" + uf.KEY_ID.to_bytes(8, "little") + bytes(64)
    text = "untrusted comment: x\n" + base64.b64encode(raw).decode() + "\n"
    return base64.b64encode(text.encode()).decode()


def android_app(path, code):
    """An APK that holds only a manifest, as aapt2 writes one. With `code` None it does not name its version code."""
    names = [0x0101021B if code is not None else 0x0101021C, 0x01010003]
    ids = struct.pack("<HHI2I", 0x0180, 8, 16, *names)
    attrs = b"".join(
        struct.pack("<IIIHBBI", 0xFFFFFFFF, i, 0xFFFFFFFF, 8, 0, 0x10, value) for i, value in ((1, 7), (0, code or 0))
    )
    element = struct.pack("<HHIII", 0x0102, 16, 36 + len(attrs), 1, 0xFFFFFFFF)
    element += struct.pack("<IIHHHHHH", 0xFFFFFFFF, 2, 20, 20, 2, 0, 0, 0) + attrs
    body = ids + element
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("AndroidManifest.xml", struct.pack("<HHI", 3, 8, 8 + len(body)) + body)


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
        self.assertEqual([k for k in [*uf.PLATFORMS, uf.ANDROID] if not k.startswith("fc2-")], [])

    def android_feed(self, code, out):
        apk = os.path.join(self.tmp.name, uf.APK)
        android_app(apk, code)
        with open(apk + ".sig", "w", encoding="ascii") as fh:
            fh.write(signature())
        self.assertEqual(self.write_feed("v2-experimental"), 0)
        out = os.path.join(self.tmp.name, out)
        os.replace(self.out, out)
        with open(out, encoding="utf-8") as fh:
            return out, json.load(fh)["platforms"]

    def test_the_android_entry_says_the_version_code_and_the_size(self):
        _, platforms = self.android_feed(100321, "a.json")
        size = os.path.getsize(os.path.join(self.tmp.name, uf.APK))
        url = f"{BASE}/v2-experimental/{uf.APK}"
        self.assertEqual(platforms[uf.ANDROID], {"signature": signature(), "url": url, "version_code": 100321, "size": size})
        self.assertEqual(platforms[SETUP].keys(), {"signature", "url"})

    def test_an_apk_without_a_version_code_is_left_out_and_the_rest_goes_out(self):
        _, platforms = self.android_feed(None, "a.json")
        self.assertEqual(list(platforms), [SETUP])

    def test_a_version_code_that_does_not_rise_is_found(self):
        old, _ = self.android_feed(100300, "old.json")
        new, _ = self.android_feed(100301, "new.json")
        none, _ = self.android_feed(None, "none.json")
        for a, b, want in ((new, old, 0), (old, old, 1), (old, new, 1), (none, old, 0), (old, none, 0)):
            self.assertEqual(run("--android-after", a, b).returncode, want, (a, b))


class ReleaseTests(unittest.TestCase):
    def test_an_apk_from_a_checkout_without_history_needs_its_version_code_set(self):
        script = os.path.join("packaging", "fc2", "android", "build-apk.sh")
        with tempfile.TemporaryDirectory() as tmp:
            git = ["git", "-c", "user.name=a", "-c", "user.email=a@example.com", "-c", "commit.gpgsign=false"]
            full, shallow = os.path.join(tmp, "full"), os.path.join(tmp, "shallow")
            os.makedirs(os.path.dirname(os.path.join(full, script)))
            shutil.copy(os.path.join(REPO, script), os.path.join(full, script))
            subprocess.run([*git, "init", "-q", full], check=True)
            subprocess.run([*git, "-C", full, "add", "."], check=True, capture_output=True)
            for _ in range(2):
                subprocess.run([*git, "-C", full, "commit", "-q", "--allow-empty", "-m", "a"], check=True)
            url = "file:///" + full.replace("\\", "/").lstrip("/")
            subprocess.run([*git, "clone", "-q", "--depth", "1", url, shallow], check=True)
            for repo, code, refused in ((shallow, "", True), (shallow, "100300", False), (full, "", False)):
                path = os.path.join(repo, script).replace("\\", "/")
                work = os.path.join(repo, "work").replace("\\", "/")
                # There is no build-engine.sh beside this copy, so nothing gets built.
                got = subprocess.run([BASH, path, work], capture_output=True, encoding="utf-8", env={**os.environ, "VERSION_CODE": code})
                self.assertNotEqual(got.returncode, 0)
                self.assertEqual("Set VERSION_CODE" in got.stderr, refused, got.stderr)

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
