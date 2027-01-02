"""Runs packaging/fc2/release.sh against a fake gh: python scripts/test_fc2_release.py"""

import base64
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

from test_update_feed import BASH, android_app

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FC2 = os.path.join(REPO, "packaging", "fc2")
SCRIPT = os.path.join(FC2, "release.sh")
WORKFLOW = os.path.join(REPO, ".github", "workflows", "fc2-app.yml")
spec = importlib.util.spec_from_file_location("update_feed", os.path.join(FC2, "update-feed.py"))
uf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(uf)

SHA = "a" * 40
R = "Paraxdev/fundacad"
DOWNLOAD = f"https://github.com/{R}/releases/download"

# One release is {"draft", "pre", "target", "assets": {name: text}}. After each change every feed people can read has
# to name only files they can download.
FAKE_GH = r'''
import json, os, re, sys

HOME = os.environ["FAKE_GH"]
STATE = os.path.join(HOME, "state.json")
with open(STATE, encoding="utf-8") as fh:
    st = json.load(fh)
args = sys.argv[1:]
with open(os.path.join(HOME, "calls"), "a", encoding="utf-8") as fh:
    fh.write(json.dumps(args) + "\n")
rel = st["releases"]


def fail(why):
    sys.exit("gh: " + why)


def opts(rest):
    named, plain, flags = {}, [], ("--draft", "--prerelease", "--latest", "--clobber", "--yes")
    it = iter(rest)
    for a in it:
        if a.startswith("--") and "=" in a:
            k, v = a.split("=", 1)
            named[k] = v
        elif a in flags:
            named[a] = "true"
        elif a.startswith("--"):
            named.setdefault(a, []).append(next(it))
        else:
            plain.append(a)
    return named, plain


if args[0] == "api":
    path = next(a for a in args if a.startswith("repos/"))
    if st.get("offline"):
        fail("could not resolve host")
    if "/releases?" in path:
        for tag, r in rel.items():
            print(tag, str(r["draft"]).lower(), str("latest.json" in r["assets"]).lower(), sep="\t")
    elif "/matching-refs/" in path:
        want = "refs/" + path.split("/matching-refs/")[1]
        for ref, sha in st["refs"].items():
            if ref.startswith(want):
                print(ref, sha, sep="\t")
    else:
        fail("unknown call " + path)
    sys.exit(0)

verb, tag = args[1], args[2]
o, plain = opts(args[3:])
if verb != "create" and tag not in rel:
    fail("release not found")
if verb == "view":
    print("\n".join(rel[tag]["assets"]))
elif verb == "download":
    for name in o["--pattern"]:
        if name not in rel[tag]["assets"]:
            fail("no asset " + name)
        with open(os.path.join(o["--dir"][0], name), "w", encoding="utf-8", errors="surrogateescape", newline="") as fh:
            fh.write(rel[tag]["assets"][name])
elif verb == "delete-asset":
    del rel[tag]["assets"][plain[0]]
elif verb == "upload":
    for p in plain:
        name = os.path.basename(p)
        if name == st.get("breaks_on"):
            fail("upload of " + name + " failed")
        if name in rel[tag]["assets"] and "--clobber" not in o:
            fail(name + " is there already")
        with open(p, encoding="utf-8", errors="surrogateescape", newline="") as fh:
            rel[tag]["assets"][name] = fh.read()
elif verb in ("create", "edit"):
    if verb == "create" and tag in rel:
        fail("release exists")
    r = rel.setdefault(tag, {"draft": False, "pre": False, "target": "", "assets": {}})
    if "--draft" in o:
        r["draft"] = o["--draft"] == "true"
    if "--prerelease" in o:
        r["pre"] = o["--prerelease"] == "true"
    if "--target" in o:
        r["target"] = o["--target"][0]
    if o.get("--latest") == "true":
        if r["pre"] or r["draft"]:
            fail("a draft or prerelease cannot be Latest")
        st["latest"] = tag
    elif not r["draft"] and "--latest" not in o:
        fail("the Latest mark was left to GitHub")
else:
    fail("unknown verb " + verb)

for t, r in rel.items():
    if r["draft"] or "latest.json" not in r["assets"] or t in ("beta", "v2-experimental"):
        continue
    for p in json.loads(r["assets"]["latest.json"])["platforms"].values():
        on, name = p["url"].split("/")[-2:]
        if on not in rel or rel[on]["draft"] or name not in rel[on]["assets"]:
            st["broken"].append([args, p["url"]])
with open(STATE, "w", encoding="utf-8") as fh:
    json.dump(st, fh)
'''


def signature():
    raw = b"ED" + uf.KEY_ID.to_bytes(8, "little") + bytes(64)
    text = "untrusted comment: x\n" + base64.b64encode(raw).decode() + "\n"
    return base64.b64encode(text.encode()).decode()


def release(version=None, tag=None, draft=False, pre=True):
    """A release as an earlier run left it, `version` None for one with no feed."""
    assets = {}
    if version:
        names = list(uf.PLATFORMS.values())
        urls = {k: {"url": f"{DOWNLOAD}/v{version}/{n}", "signature": "x"} for k, n in uf.PLATFORMS.items()}
        assets = dict.fromkeys([] if tag == "v2-rc" else names, "old")
        assets["latest.json"] = json.dumps({"version": version, "platforms": urls})
    return {"draft": draft, "pre": pre, "target": "", "assets": assets}


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = tmp.name
        self.bin = os.path.join(self.home, "bin")
        os.mkdir(self.bin)
        self.write("fake_gh.py", FAKE_GH)
        self.write("bin/gh", '#!/usr/bin/env bash\nexec "$PYTHON" "$FAKE_GH/fake_gh.py" "$@"\n')
        os.chmod(os.path.join(self.bin, "gh"), 0o755)
        self.state(releases={"v1.0.739": release(pre=False), "beta": release("1.0.739", "beta")}, latest="v1.0.739")

    def write(self, name, text):
        path = os.path.join(self.home, *name.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text)

    def state(self, **changes):
        path = os.path.join(self.home, "state.json")
        st = {"releases": {}, "refs": {}, "latest": None, "broken": []}
        if os.path.exists(path):
            with open(path, encoding="utf-8") as fh:
                st = json.load(fh)
        more = changes.pop("add", {})
        st.update(changes)
        st["releases"].update(more)
        with open(path, "w", encoding="utf-8") as fh:
            json.dump(st, fh)
        return st

    def dist(self, version, tag=None):
        shutil.rmtree(os.path.join(self.home, "dist"), ignore_errors=True)
        names = [*uf.PLATFORMS.values(), "fundacad.gears-1.0.0.fplugin", "fundacad-2-plugins.json"]
        for n in names:
            self.write(f"dist/{n}", f"{n} of {version}")
            self.write(f"dist/{n}.sig", signature())
        index = {"plugins": [{"url": f"{DOWNLOAD}/{tag or 'v' + version}/fundacad.gears-1.0.0.fplugin"}]}
        self.write("dist/fundacad-2-plugins.json", json.dumps(index))
        return names

    def run_script(self, verb, kind, version, **env):
        calls = os.path.join(self.home, "calls")
        if os.path.exists(calls):
            os.remove(calls)
        env = {
            "R": R, "KIND": kind, "VERSION": version, "REF": "refs/heads/main", "SHA": SHA, "SIGNING": "true",
            "SIGN_RESULT": "success", "DRY_RUN": "false", "FAKE_GH": self.home.replace("\\", "/"),
            "PYTHON": sys.executable.replace("\\", "/"), **env,
        }
        # Git Bash puts its own folders before PATH, where a real gh would be found first.
        line = 'cd "$FAKE_GH"; PATH="$PWD/bin:$PATH"; exec bash "$0" "$@"'
        args = [verb] + (["dist"] if verb == "publish" else [])
        got = subprocess.run(
            [BASH, "-c", line, SCRIPT.replace("\\", "/"), *args],
            capture_output=True, encoding="utf-8", env={**os.environ, **env},
        )
        self.calls = []
        if os.path.exists(calls):
            with open(calls, encoding="utf-8") as fh:
                self.calls = [json.loads(line) for line in fh]
        self.said = got.stdout + got.stderr
        return got.returncode

    def writes(self):
        """What the last run changed on GitHub: verb, tag, then the files or the marks it set."""
        out = []
        for a in self.calls:
            if a[0] != "release" or a[1] in ("view", "download"):
                continue
            files = [os.path.basename(x) for x in a[3:] if re.search(r"\.\w+$", x) and x != a[a.index("--repo") + 1]]
            marks = [x for x in a if x.startswith(("--draft", "--pre", "--latest"))]
            out.append((a[1], a[2], *(files if a[1] in ("upload", "delete-asset") else marks)))
        return out

    def refused(self, why):
        self.assertIn(why, self.said)
        self.assertEqual(self.writes(), [])

    def feed(self, tag):
        return json.loads(self.state()["releases"][tag]["assets"]["latest.json"])

    def test_a_first_candidate_goes_out_beside_latest_and_opens_the_feed(self):
        names = self.dist("2.0.0-rc.1")
        self.assertEqual(self.run_script("check", "rc", "2.0.0-rc.1"), 0, self.said)
        self.assertEqual(self.said.strip(), "tag=v2.0.0-rc.1")
        self.assertEqual(self.writes(), [])
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.1"), 0, self.said)
        w = self.writes()
        files = w.pop(1)
        self.assertEqual(files[:2], ("upload", "v2.0.0-rc.1"))
        self.assertEqual(sorted(files[2:]), sorted([*names, *(n + ".sig" for n in names), "SHA256SUMS.txt"]))
        self.assertEqual(w, [
            ("create", "v2.0.0-rc.1", "--draft"),
            ("upload", "v2.0.0-rc.1", "latest.json"),
            ("edit", "v2.0.0-rc.1", "--draft=false", "--prerelease=true", "--latest=false"),
            ("create", "v2-rc", "--prerelease", "--latest=false"),
            ("upload", "v2-rc", "fundacad-2-plugins.json"),
            ("upload", "v2-rc", "latest.json"),
        ])
        st = self.state()
        self.assertEqual((st["latest"], st["broken"]), ("v1.0.739", []))
        self.assertEqual(st["releases"]["v2.0.0-rc.1"]["target"], SHA)
        self.assertEqual(self.feed("v2-rc"), self.feed("v2.0.0-rc.1"))
        self.assertEqual(self.feed("v2-rc")["version"], "2.0.0-rc.1")
        self.assertEqual(set(self.feed("v2-rc")["platforms"]), set(uf.PLATFORMS))
        self.assertEqual(sorted(st["releases"]["v2-rc"]["assets"]), ["fundacad-2-plugins.json", "latest.json"])

    def test_the_android_app_goes_out_when_it_was_built_and_is_in_the_feed(self):
        apk = uf.APK
        self.dist("2.0.0-rc.1")
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.1", DRY_RUN="true"), 0, self.said)
        self.assertIn(f"{uf.ANDROID} left out", self.said)
        self.assertNotIn(f"`{apk}`", self.said)
        android_app(os.path.join(self.home, "dist", apk), 100321)
        self.assertNotEqual(self.run_script("publish", "rc", "2.0.0-rc.1"), 0)
        self.refused(f"{apk} has no signature")
        self.write(f"dist/{apk}.sig", signature())
        # What the build job hands to the signing job lands in the same folder.
        self.write("dist/android-unsigned.apk", "unsigned")
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.1", DRY_RUN="true"), 0, self.said)
        self.assertIn(f"`{apk}` is for Android 10", self.said)
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.1"), 0, self.said)
        assets = self.state()["releases"]["v2.0.0-rc.1"]["assets"]
        self.assertIn(apk, assets["SHA256SUMS.txt"])
        self.assertEqual([n for n in assets if "android" in n], [apk, f"{apk}.sig"])
        self.assertEqual(set(self.feed("v2.0.0-rc.1")["platforms"]), {*uf.PLATFORMS, uf.ANDROID})
        self.assertEqual(self.feed("v2-rc")["platforms"][uf.ANDROID]["version_code"], 100321)
        self.assertEqual(self.state()["broken"], [])

        # Android would refuse an APK whose number did not rise, so the next version does not go out with one.
        for code, out in ((100321, False), (100322, True)):
            self.dist("2.0.0-rc.2")
            android_app(os.path.join(self.home, "dist", apk), code)
            self.write(f"dist/{apk}.sig", signature())
            self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.2") == 0, out, self.said)
            if not out:
                self.refused("the version code of the Android app is not above")

    def candidate(self):
        self.state(add={"v2.0.0-rc.1": release("2.0.0-rc.1"), "v2-rc": release("2.0.0-rc.1", "v2-rc")})

    def test_the_finished_version_is_latest_and_reaches_the_candidate_people(self):
        self.candidate()
        self.dist("2.0.0")
        self.assertEqual(self.run_script("check", "stable", "2.0.0"), 0, self.said)
        self.assertEqual(self.run_script("publish", "stable", "2.0.0"), 0, self.said)
        self.assertEqual([x for x in self.writes() if len(x) < 6], [
            ("create", "v2.0.0", "--draft"),
            ("upload", "v2.0.0", "latest.json"),
            ("edit", "v2.0.0", "--draft=false", "--prerelease=false", "--latest=true"),
            ("edit", "v2-rc", "--prerelease", "--latest=false"),
            ("upload", "v2-rc", "fundacad-2-plugins.json"),
            ("upload", "v2-rc", "latest.json"),
        ])
        st = self.state()
        self.assertEqual((st["latest"], st["broken"]), ("v2.0.0", []))
        self.assertIn("fundacad-2-plugins.json", st["releases"]["v2.0.0"]["assets"])
        self.assertEqual(self.feed("v2.0.0")["version"], "2.0.0")
        self.assertEqual(self.feed("v2-rc"), self.feed("v2.0.0"))

    def test_a_fix_of_the_finished_version_leaves_a_newer_candidate_alone(self):
        self.state(add={"v2.0.0": release("2.0.0"), "v2.1.0-rc.1": release("2.1.0-rc.1"),
                        "v2-rc": release("2.1.0-rc.1", "v2-rc")})
        self.dist("2.0.1")
        self.assertEqual(self.run_script("publish", "stable", "2.0.1"), 0, self.said)
        self.assertEqual({x[1] for x in self.writes()}, {"v2.0.1"})
        self.assertEqual(self.state()["latest"], "v2.0.1")
        self.assertEqual(self.feed("v2-rc")["version"], "2.1.0-rc.1")

    def test_a_late_try_of_an_older_run_cannot_strand_the_finished_android_app(self):
        def with_app(version, code, tag=None):
            r = release(version, tag, pre=tag is not None or "-rc." in version)
            feed = json.loads(r["assets"]["latest.json"])
            feed["platforms"][uf.ANDROID] = {"url": f"{DOWNLOAD}/v{version}/{uf.APK}", "version_code": code}
            r["assets"]["latest.json"] = json.dumps(feed)
            r["assets"].setdefault(uf.APK, "old")
            return r

        self.state(add={"v2.1.0-rc.1": with_app("2.1.0-rc.1", 100400), "v2-rc": with_app("2.1.0-rc.1", 100400, "v2-rc"),
                        "v2.0.0": release("2.0.0", pre=False), "v2.0.1": with_app("2.0.1", 100402)})
        for code, out in ((100401, False), (100403, True)):
            self.dist("2.1.0")
            android_app(os.path.join(self.home, "dist", uf.APK), code)
            self.write(f"dist/{uf.APK}.sig", signature())
            self.assertEqual(self.run_script("publish", "stable", "2.1.0") == 0, out, self.said)
            if not out:
                self.refused("not above the one v2.0.1 has")
        self.assertEqual(self.state()["latest"], "v2.1.0")

    def test_a_late_candidate_cannot_strand_the_finished_android_app(self):
        stable = release("2.0.1", pre=False)
        feed = json.loads(stable["assets"]["latest.json"])
        feed["platforms"][uf.ANDROID] = {"url": f"{DOWNLOAD}/v2.0.1/{uf.APK}", "version_code": 100402}
        stable["assets"]["latest.json"] = json.dumps(feed)
        stable["assets"][uf.APK] = "old"
        self.state(add={"v2.0.1": stable})
        version = "2.1.0-rc.1"
        self.dist(version)
        android_app(os.path.join(self.home, "dist", uf.APK), 100401)
        self.write(f"dist/{uf.APK}.sig", signature())
        self.assertNotEqual(self.run_script("publish", "rc", version), 0)
        self.refused("not above the one v2.0.1 has")

    def test_a_dry_run_changes_nothing_and_still_checks(self):
        for kind, version in (("rc", "2.0.0-rc.1"), ("stable", "2.0.0")):
            for flag in ("true", "", "no"):
                self.dist(version)
                before = self.state()
                self.assertEqual(self.run_script("publish", kind, version, DRY_RUN=flag), 0, self.said)
                self.assertIn(f"v{version} would go out", self.said)
                self.assertEqual((self.writes(), self.state()), ([], before))
        os.remove(os.path.join(self.home, "dist", "fundacad.gears-1.0.0.fplugin.sig"))
        self.assertNotEqual(self.run_script("publish", "stable", "2.0.0", DRY_RUN="true"), 0)
        self.refused("fundacad.gears-1.0.0.fplugin has no signature")

    def test_a_version_that_does_not_fit_the_kind_is_refused(self):
        rc = ("2.0.0", "2.0.0-rc", "2.0.0-rc.0", "2.0.0-rc.01", "2.0.0-indev.4", "v2.0.0-rc.1", "2.0-rc.1", "1.9.0-rc.1", "")
        stable = ("2.0.0-rc.1", "2.0.0-indev.4", "v2.0.0", "2.0", "2.00.0", "1.0.800", "2.0.0 ", "2.0.0;ls", "")
        for kind, versions in (("rc", rc), ("stable", stable), ("beta", ("2.0.0",))):
            for v in versions:
                for verb in ("check", "publish"):
                    self.dist("2.0.0")
                    self.assertNotEqual(self.run_script(verb, kind, v), 0, (kind, v))
                    self.assertEqual(self.calls, [], (kind, v))

    def test_only_main_makes_a_release(self):
        self.dist("2.0.0")
        for ref in ("refs/heads/dev", "refs/tags/main", "refs/heads/feat/main", ""):
            for verb in ("check", "publish"):
                self.assertNotEqual(self.run_script(verb, "stable", "2.0.0", REF=ref), 0, ref)
                self.refused("built from main only")

    def test_a_version_that_is_not_newer_is_refused(self):
        self.candidate()
        self.state(add={"v2.0.0-rc.10": release("2.0.0-rc.10")})
        for v in ("2.0.0-rc.1", "2.0.0-rc.9", "2.0.0-rc.10"):
            self.assertNotEqual(self.run_script("check", "rc", v), 0, v)
            self.refused("already out")
        self.assertEqual(self.run_script("check", "rc", "2.0.0-rc.11"), 0, self.said)
        self.state(add={"v2.0.0": release("2.0.0"), "v2.0.1": release("2.0.1", draft=True)})
        for kind, v in (("rc", "2.0.0-rc.11"), ("stable", "2.0.0")):
            self.assertNotEqual(self.run_script("check", kind, v), 0, v)
            self.refused("already out")
        self.assertEqual(self.run_script("check", "stable", "2.0.1"), 0, self.said)
        self.state(add={"v2-rc": release("2.1.0-rc.4", "v2-rc")})
        self.assertNotEqual(self.run_script("check", "rc", "2.1.0-rc.3"), 0)
        self.refused("feed already has 2.1.0-rc.4")

    def test_unsigned_downloads_are_refused(self):
        self.dist("2.0.0")
        self.assertNotEqual(self.run_script("check", "stable", "2.0.0", SIGNING=""), 0)
        self.refused("signing is off")
        self.assertNotEqual(self.run_script("publish", "stable", "2.0.0", SIGN_RESULT="failure"), 0)
        self.refused("not signed")

    def test_a_plugin_list_of_another_release_is_refused(self):
        self.dist("2.0.0", tag="v2-experimental")
        self.assertNotEqual(self.run_script("publish", "stable", "2.0.0"), 0)
        self.refused("does not point at v2.0.0")

    def test_an_unreadable_release_list_or_a_taken_tag_stops_it(self):
        self.dist("2.0.0")
        self.state(offline=True)
        self.assertNotEqual(self.run_script("publish", "stable", "2.0.0"), 0)
        self.refused("could not be read")
        self.state(offline=False, refs={"refs/tags/v2.0.0": "b" * 40})
        self.assertNotEqual(self.run_script("publish", "stable", "2.0.0"), 0)
        self.refused("already exists on another commit")
        # matching-refs answers with every tag that starts the same.
        self.state(refs={"refs/tags/v2.0.0-rc.1": "b" * 40, "refs/tags/v2.0.0": SHA})
        self.assertEqual(self.run_script("check", "stable", "2.0.0"), 0, self.said)

    def test_a_run_that_broke_off_is_finished_by_the_next_try(self):
        self.candidate()
        self.dist("2.0.0-rc.2")
        self.state(breaks_on="latest.json")
        self.assertNotEqual(self.run_script("publish", "rc", "2.0.0-rc.2"), 0)
        self.assertTrue(self.state()["releases"]["v2.0.0-rc.2"]["draft"])
        self.assertEqual(self.feed("v2-rc")["version"], "2.0.0-rc.1")
        self.state(breaks_on=None)["releases"]
        st = self.state()
        st["releases"]["v2.0.0-rc.2"]["assets"]["stale.exe"] = "old"
        self.state(releases=st["releases"])
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.2"), 0, self.said)
        self.assertNotIn("stale.exe", self.state()["releases"]["v2.0.0-rc.2"]["assets"])
        self.assertEqual(self.feed("v2-rc")["version"], "2.0.0-rc.2")

        # The version went out but v2-rc did not follow.
        st = self.state()
        st["releases"]["v2-rc"] = release("2.0.0-rc.1", "v2-rc")
        self.state(releases=st["releases"])
        self.assertEqual(self.run_script("publish", "rc", "2.0.0-rc.2"), 0, self.said)
        self.assertEqual({x[1] for x in self.writes()}, {"v2-rc"})
        self.assertEqual(self.feed("v2-rc"), self.feed("v2.0.0-rc.2"))
        self.assertEqual(self.state()["broken"], [])

        self.write("dist/fundacad.gears-1.0.0.fplugin", "another build")
        self.assertNotEqual(self.run_script("publish", "rc", "2.0.0-rc.2"), 0)
        self.refused("already out with other files")


class WorkflowTests(unittest.TestCase):
    def setUp(self):
        with open(WORKFLOW, encoding="utf-8") as fh:
            text = fh.read()
        self.jobs = dict(re.findall(r"^  (fc2-[\w-]+):\n(.*?)(?=^  \S|\Z)", text.split("\njobs:\n")[1], re.M | re.S))
        self.text = text

    def test_a_release_only_starts_by_hand_and_dry_unless_told(self):
        self.assertRegex(self.text, r"dry_run:\n.*\n\s+type: boolean\n\s+default: true\n")
        for word in ("workflow_dispatch", "inputs.kind != 'tests'"):
            self.assertIn(word, self.jobs["fc2-release"].split("runs-on")[0])
        self.assertIn("DRY_RUN: ${{ inputs.dry_run }}", self.jobs["fc2-release"])

    def test_the_release_waits_for_every_job_and_the_develop_job_only_runs_on_a_push_to_dev(self):
        needs = "needs: [fc2-version, fc2-app, fc2-package, fc2-fplugins, fc2-flatpak, fc2-sign]"
        for job in ("fc2-release", "fc2-experimental"):
            self.assertIn(needs, self.jobs[job])
        gate = self.jobs["fc2-experimental"].split("runs-on")[0]
        self.assertIn("github.event_name == 'push' && github.ref == 'refs/heads/dev'", gate)

    def gate(self, job):
        return self.jobs[job].split("    runs-on")[0]

    def test_a_failed_android_build_stops_no_release(self):
        for job in ("fc2-android", "fc2-android-sign"):
            self.assertIn("    continue-on-error: true\n", self.jobs[job])
        for job in ("fc2-sign", "fc2-release"):
            gate = self.gate(job)
            self.assertIn("!cancelled() &&", gate)
            named = re.findall(r"needs\.(fc2-[\w-]+)\.result == 'success'", gate)
            needs = re.search(r"needs: \[(.*)\]", gate)[1].split(", ")
            self.assertEqual(sorted(named), sorted(n for n in needs if "android" not in n), job)
        self.assertNotIn("android", self.gate("fc2-experimental"))
        # Else the updater's signatures would not wait for the APK.
        self.assertIn("fc2-android-sign", self.gate("fc2-sign"))

    def test_only_the_signing_job_sees_the_android_key_and_nothing_goes_out_without_it(self):
        with_key = [n for n, job in self.jobs.items() if "secrets.ANDROID_KEYSTORE" in job]
        self.assertEqual(with_key, ["fc2-android-sign"])
        sign, build = self.jobs["fc2-android-sign"], self.jobs["fc2-android"]
        self.assertIn("environment: updater-signing", sign)
        self.assertNotIn("environment:", build)
        self.assertIn("--unsigned", build)
        self.assertIn("rm -rf dist/android-unsigned.apk", self.jobs["fc2-sign"])
        self.assertRegex(sign, r"upload-artifact@.*\n\s+if: steps\.sign\.outputs\.signed == 'true'")
        step = textwrap.dedent(re.search(r"        run: \|\n(.*?)(?=\n      - )", sign, re.S)[1])
        for key, password in (("", ""), ("eA==", ""), ("", "x")):
            with tempfile.TemporaryDirectory() as home:
                got = subprocess.run([BASH, "-c", step], cwd=home, capture_output=True, encoding="utf-8", env={
                    **os.environ, "GITHUB_OUTPUT": "out", "ANDROID_KEYSTORE_BASE64": key, "KEYSTORE_PASSWORD": password,
                    "KEYSTORE": "key.p12", "APK": "out.apk"})
                self.assertEqual((got.returncode, os.listdir(home)), (0, []), got.stderr)
                self.assertIn("publishes no APK", got.stdout)

    def test_the_android_version_code_rises_and_is_above_a_build_by_hand(self):
        step = re.search(r"        run: \|\n(.*?)\n\n", self.jobs["fc2-android"], re.S)[1]
        codes = []
        for run in ("9", "10", "4000"):
            with tempfile.TemporaryDirectory() as home:
                env = {**os.environ, "GITHUB_RUN_NUMBER": run, "RUNNER_TEMP": "t", "JAVA_HOME_17_X64": "j",
                       "GITHUB_ENV": "env", "GITHUB_PATH": "path"}
                subprocess.run([BASH, "-eu", "-c", textwrap.dedent(step)], cwd=home, env=env, check=True)
                with open(os.path.join(home, "env"), encoding="utf-8") as fh:
                    codes.append(int(dict(line.strip().split("=", 1) for line in fh)["VERSION_CODE"]))
        self.assertEqual(codes, [100009, 100010, 104000])

    def pick(self, **env):
        """Runs the step that picks the version, with a release.sh that only echoes."""
        step = self.jobs["fc2-version"].split("        run: |\n")[1]
        with tempfile.TemporaryDirectory() as home:
            os.makedirs(os.path.join(home, "crates", "fundacad-app"))
            os.makedirs(os.path.join(home, "packaging", "fc2"))
            shutil.copy(os.path.join(REPO, "crates", "fundacad-app", "VERSION"), os.path.join(home, "crates", "fundacad-app"))
            with open(os.path.join(home, "packaging", "fc2", "release.sh"), "w", newline="\n") as fh:
                fh.write('[ "$1" = check ] && [ "$VERSION" != bad ] && echo "tag=v$VERSION"\n')
            got = subprocess.run([BASH, "-eo", "pipefail", "-c", textwrap.dedent(step)], cwd=home,
                                 env={**os.environ, "GITHUB_OUTPUT": "out", "RUN": "412", **env})
            out = os.path.join(home, "out")
            if not os.path.exists(out):
                return got.returncode, {}
            with open(out, encoding="utf-8") as fh:
                return got.returncode, dict(line.strip().split("=", 1) for line in fh)

    def test_develop_counts_up_from_its_file_and_a_release_takes_its_input(self):
        with open(os.path.join(REPO, "crates", "fundacad-app", "VERSION"), encoding="utf-8") as fh:
            base = fh.read().strip().removesuffix(".0")
        code, out = self.pick(GITHUB_EVENT_NAME="push", RELEASE="")
        self.assertEqual((code, out), (0, {"version": f"{base}.412", "tag": "v2-experimental"}))
        code, out = self.pick(GITHUB_EVENT_NAME="workflow_dispatch", RELEASE="2.0.0-rc.1")
        self.assertEqual((code, out), (0, {"version": "2.0.0-rc.1", "tag": "v2.0.0-rc.1"}))
        code, out = self.pick(GITHUB_EVENT_NAME="workflow_dispatch", RELEASE="bad")
        self.assertNotEqual(code, 0)
        self.assertNotIn("version", out)


if __name__ == "__main__":
    unittest.main()
