"""Runs packaging/fc2/changelog.sh on a made-up history: python scripts/test_changelog.py"""

import os
import shutil
import subprocess
import tempfile
import unittest

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRIPT = os.path.join(REPO, "packaging", "fc2", "changelog.sh")
GIT_BASH = r"C:\Program Files\Git\bin\bash.exe"
BASH = GIT_BASH if os.name == "nt" and os.path.exists(GIT_BASH) else shutil.which("bash")


class Changelog(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = tmp.name
        self.env = dict(os.environ, CHANGELOG_REPO=self.home, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                        GIT_AUTHOR_NAME="a", GIT_AUTHOR_EMAIL="a@b", GIT_COMMITTER_NAME="a", GIT_COMMITTER_EMAIL="a@b")
        self.git("init", "-q")

    def git(self, *args):
        subprocess.run(["git", "-C", self.home, *args], env=self.env, check=True, capture_output=True)

    def commit(self, subject, tag=None):
        self.git("commit", "-q", "--allow-empty", "-m", subject)
        if tag:
            self.git("tag", tag)

    def notes(self, *args):
        got = subprocess.run([BASH, SCRIPT, *(args or ["HEAD"])], env=self.env, capture_output=True, text=True,
                             encoding="utf-8")
        self.assertEqual(got.returncode, 0, got.stderr)
        return got.stdout

    def history(self):
        self.commit("changelog(new): Old news", tag="v1.0.700")
        self.commit("changelog(new): In the first release", tag="v2.0.0")
        self.commit("changelog(fix): In the candidate")
        self.commit("chore: cut", tag="v2.1.0-rc.1")
        self.git("tag", "v2-rc")
        self.commit("changelog(fix): A fix")
        self.commit("feat: not an entry")
        self.commit("changelog(new): A thing")
        self.commit("changelog(faster): Quicker")
        self.commit("changelog(new): Another thing")

    def test_entries_since_the_newest_candidate_are_sorted_by_kind(self):
        self.history()
        self.assertEqual(self.notes(), "## Changes since 2.1.0-rc.1\n\n### New\n\n- A thing\n- Another thing\n\n"
                                       "### Faster\n\n- Quicker\n\n### Fixed\n\n- A fix\n\n")

    def test_a_finished_release_counts_from_the_last_finished_one(self):
        self.history()
        got = self.notes("HEAD", "stable")
        self.assertIn("## Changes since 2.0.0\n", got)
        self.assertIn("- In the candidate\n- A fix\n", got)
        self.assertNotIn("In the first release", got)

    def test_a_release_does_not_count_from_its_own_tag(self):
        self.history()
        self.git("tag", "v2.1.0-rc.2")
        self.assertIn("## Changes since 2.1.0-rc.1\n", self.notes())

    def test_a_finished_release_is_newer_than_its_candidates(self):
        self.commit("chore: a", tag="v2.0.0-rc.1")
        self.commit("chore: b", tag="v2.0.0")
        self.commit("changelog(fix): A fix")
        self.assertIn("## Changes since 2.0.0\n", self.notes())

    def test_nothing_to_say_prints_nothing(self):
        self.commit("feat: a", tag="v2.0.0")
        self.commit("fix: b")
        self.assertEqual(self.notes(), "")


if __name__ == "__main__":
    unittest.main()
