"""Runs packaging/fc2/early.sh against a fake gh: python scripts/test_early_release.py"""

import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRIPT = os.path.join(REPO, "packaging", "fc2", "early.sh")
GIT_BASH = r"C:\Program Files\Git\bin\bash.exe"
BASH = GIT_BASH if os.name == "nt" and os.path.exists(GIT_BASH) else shutil.which("bash")

# `passes` lists what the run holds at each look: the artifact names and whether fc2-sign is listed.
FAKE_GH = r'''
import io, json, os, sys, zipfile

sys.stdout.reconfigure(newline="\n")

HOME = os.environ["FAKE_GH"]
STATE = os.path.join(HOME, "state.json")
with open(STATE, encoding="utf-8") as fh:
    st = json.load(fh)
args = sys.argv[1:]
rel = st["releases"]
now = st["passes"][min(st["look"], len(st["passes"]) - 1)]


def save():
    with open(STATE, "w", encoding="utf-8") as fh:
        json.dump(st, fh)


def fail(why):
    save()
    sys.exit("gh: " + why)


if args[0] == "api":
    if args[1] == "-X":
        st["tag_moves"] += 1
        save()
        sys.exit(0)
    path = args[1]
    if path.endswith("&per_page=1"):
        print(st["newest"])
    elif path.endswith("/jobs?per_page=100"):
        print(1 if now["signing"] else 0)
    elif path.endswith("/artifacts?per_page=100"):
        if now.get("unlisted"):
            st["look"] += 1
            print('{"message": "Server Error"}')
            fail("HTTP 502")
        for i, name in enumerate(st["artifacts"]):
            if name in now["made"] and name.lower().startswith("fundacad-2-experimental-"):
                print(i, name)
        st["look"] += 1
    else:
        name = st["artifacts"][int(path.split("/")[-2])]
        if name in st["breaks"]:
            st["breaks"].remove(name)
            fail("download failed")
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr(name, name)
        sys.stdout.buffer.write(buf.getvalue())
    save()
    sys.exit(0)

verb, tag = args[1], args[2]
if verb != "create" and tag not in rel:
    fail("release not found")
if verb == "view":
    print("\n".join(rel[tag]["assets"]))
elif verb == "delete-asset":
    rel[tag]["assets"].remove(args[3])
elif verb == "upload":
    for p in args[3:]:
        if os.path.isfile(p):
            rel[tag]["assets"].append(os.path.basename(p))
elif verb in ("create", "edit"):
    r = rel.setdefault(tag, {"assets": []})
    r["pre"] = "--prerelease" in args
    r["latest"] = "--latest=false" not in args
    with open(args[args.index("--notes-file") + 1], encoding="utf-8") as fh:
        r["notes"] = fh.read()
save()
'''

APK = "fundacad-2-experimental-android-arm64.apk"
ZIP = "fundacad-2-experimental-windows-x64.zip"
BUNDLE = "FundaCAD-2-experimental-x86_64.flatpak"
UNSIGNED = "fc2-android-unsigned"


class Early(unittest.TestCase):
    def run_script(self, passes, releases=None, breaks=(), code=0, newest=7):
        with tempfile.TemporaryDirectory() as tmp:
            state = os.path.join(tmp, "state.json")
            with open(state, "w", encoding="utf-8") as fh:
                json.dump({"releases": releases or {}, "passes": passes, "look": 0, "tag_moves": 0, "breaks": list(breaks), "newest": newest,
                           "artifacts": [APK, ZIP, BUNDLE, UNSIGNED]}, fh)
            fake = os.path.join(tmp, "fake.py")
            with open(fake, "w", encoding="utf-8") as fh:
                fh.write(FAKE_GH)
            gh = os.path.join(tmp, "gh")
            with open(gh, "w", encoding="utf-8", newline="\n") as fh:
                fh.write(textwrap.dedent(f"""\
                    #!/usr/bin/env bash
                    exec "{sys.executable.replace(os.sep, '/')}" "{fake.replace(os.sep, '/')}" "$@"
                    """))
            os.chmod(gh, 0o755)
            env = dict(os.environ, FAKE_GH=tmp, GH_TOKEN="x", R="o/r", RUN_ID="7", SHA="a" * 40,
                       VERSION="2.1.0-indev.9", INTERVAL="0", PATH=tmp + os.pathsep + os.environ["PATH"])
            done = subprocess.run([BASH, SCRIPT], env=env, capture_output=True, text=True, encoding="utf-8",
                                  timeout=120)
            self.assertEqual(done.returncode, code, done.stdout + done.stderr)
            with open(state, encoding="utf-8") as fh:
                return json.load(fh), done.stdout

    def test_each_download_goes_up_once_as_it_appears(self):
        st, out = self.run_script([
            {"made": [UNSIGNED], "signing": False},
            {"made": [UNSIGNED, APK], "signing": False},
            {"made": [UNSIGNED, APK, ZIP, BUNDLE], "signing": True},
        ])
        early = st["releases"]["v2-early"]
        self.assertEqual(early["assets"], [APK, ZIP, BUNDLE])
        self.assertTrue(early["pre"])
        self.assertFalse(early["latest"])
        self.assertIn("Untested", early["notes"])
        self.assertIn("2.1.0-indev.9", early["notes"])
        self.assertEqual(st["look"], 3)
        self.assertEqual(st["tag_moves"], 1)

    def test_the_last_runs_files_go_and_no_other_release_is_touched(self):
        st, _ = self.run_script(
            [{"made": [APK], "signing": True}],
            releases={"v2-early": {"assets": [ZIP, "old.sig"]}, "v2-experimental": {"assets": [ZIP, "latest.json"]}},
        )
        self.assertEqual(st["releases"]["v2-early"]["assets"], [APK])
        self.assertEqual(st["releases"]["v2-experimental"]["assets"], [ZIP, "latest.json"])

    def test_the_old_files_stay_while_this_run_has_none(self):
        old = {"v2-early": {"assets": [ZIP]}}
        st, out = self.run_script([{"made": [UNSIGNED], "signing": True}], releases=old)
        self.assertEqual(st["releases"]["v2-early"]["assets"], [ZIP])
        self.assertEqual(st["tag_moves"], 0)

\
    def test_a_download_that_never_goes_up_fails_the_job(self):
        st, out = self.run_script(
            [{"made": [APK], "signing": True}], releases={"v2-early": {"assets": [ZIP]}}, breaks=[APK] * 5, code=1)
        self.assertEqual(st["releases"]["v2-early"]["assets"], [ZIP])
        self.assertEqual(st["look"], 5)

    def test_a_failed_download_is_tried_again_after_the_last_build(self):
        st, out = self.run_script([{"made": [APK], "signing": True}], breaks=[APK])
        self.assertEqual(st["releases"]["v2-early"]["assets"], [APK])
        self.assertIn("could not post", out)

    def test_a_failed_listing_is_tried_again(self):
        st, _ = self.run_script([{"made": [APK], "signing": True, "unlisted": True}, {"made": [APK], "signing": True}])
        self.assertEqual(st["releases"]["v2-early"]["assets"], [APK])

    def test_an_older_run_started_again_changes_nothing(self):
        st, _ = self.run_script(
            [{"made": [APK], "signing": True}], releases={"v2-early": {"assets": [ZIP]}}, newest=8)
        self.assertEqual(st["releases"]["v2-early"]["assets"], [ZIP])
        self.assertEqual(st["tag_moves"], 0)


if __name__ == "__main__":
    unittest.main()
